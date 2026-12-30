//! The PDF of the print (M2-T29): pages, sizes, scale, the test square, the same bytes,
//! the accents, and every point of every cutting line where it should be.
//!
//! The streams are not compressed, so the tests read the operators of the content of each
//! page as they are written.

#![allow(clippy::many_single_char_names)]

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{Bands, Edging, EdgingKind, Facings, PdfError, PrintMeta, Zips, write_pdf};
use mou_pattern::allowance::{CutLine, NotchMark, NotchMarkKind};
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind, SeamSide, SeamTable};
use mou_pattern::sheet::{
    PIECE_GAP_MM, Paper, PrintGather, PrintPiece, Sheet, SheetWorkspace, Turn, layout,
};

const PT: f64 = 72.0 / 25.4;
const CUT_PT: f64 = 0.35 * PT;

/// A rectangle piece `w` by `h` mm, y down, counter-clockwise on the table, with a cutting
/// line 10 mm outside it.
fn rectangle(w: f64, h: f64) -> (PatternPiece, CutLine) {
    let ring = |m: f64| {
        vec![
            DVec2::new(-m, -m),
            DVec2::new(-m, h + m),
            DVec2::new(w + m, h + m),
            DVec2::new(w + m, -m),
            DVec2::new(-m, -m),
        ]
    };
    let points = ring(0.0);
    let piece = PatternPiece {
        points,
        rim_at: vec![0, 1, 2, 3, 4],
        edges: vec![PatternEdge {
            arc: 0,
            curve: 0,
            kind: RimKind::Free,
            line: 0..5,
            len_mm: 2.0 * (w + h),
        }],
        bbox: [DVec2::ZERO, DVec2::new(w, h)],
        grain: [DVec2::new(w / 2.0, h - 20.0), DVec2::new(w / 2.0, 20.0)],
        label_at: DVec2::new(w / 2.0, h / 2.0),
        label_room_mm: w.min(h) / 2.0,
        ..PatternPiece::default()
    };
    let cut = CutLine {
        points: ring(10.0),
        bbox: [DVec2::splat(-10.0), DVec2::new(w + 10.0, h + 10.0)],
        grain: piece.grain,
        darts: Vec::new(),
        fold: None,
    };
    (piece, cut)
}

struct Parts {
    items: Vec<(String, PatternPiece, CutLine, Vec<NotchMark>)>,
}

impl Parts {
    fn new(boxes: &[(&str, f64, f64)]) -> Self {
        let items = boxes
            .iter()
            .map(|&(name, w, h)| {
                let (piece, cut) = rectangle(w, h);
                let notch = NotchMark {
                    notch: 0,
                    from: DVec2::new(-10.0, h / 2.0),
                    to: DVec2::new(-3.0, h / 2.0),
                    kind: NotchMarkKind::Snip,
                };
                (name.to_owned(), piece, cut, vec![notch])
            })
            .collect();
        Self { items }
    }

    fn pieces(&self) -> Vec<PrintPiece<'_>> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, (name, piece, cut, marks))| PrintPiece {
                piece,
                cut_line: cut,
                notches: marks,
                name,
                mirrored_pair: i == 0,
                centre: &[],
                gather: &[],
            })
            .collect()
    }
}

fn seam_table(len: [f64; 2]) -> SeamTable {
    let mut table = SeamTable::default();
    let side = |piece| SeamSide {
        piece,
        edge: 0,
        reversed: piece == 1,
        twin: false,
    };
    table.seams.push(Seam {
        arc: 0,
        curve: 0,
        kind: SeamKind::Join,
        sides: [side(0), side(1)],
        label: 0,
        len_mm: len,
        fullness: [1.0; 2],
        run: 0,
    });
    table
}

struct Printed {
    bytes: Vec<u8>,
    sheet: Sheet,
}

fn print(parts: &Parts, paper: Paper, title: &str) -> Printed {
    let pieces = parts.pieces();
    let mut sheet = Sheet::new();
    layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let mut bytes = Vec::new();
    let meta = PrintMeta {
        lang: Lang::It,
        title,
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    write_pdf(
        &pieces,
        &seam_table([200.0, 200.4]),
        &sheet,
        &meta,
        &mut bytes,
    )
    .expect("a pdf");
    Printed { bytes, sheet }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The content of each page, in order: cover first.
fn streams(bytes: &[u8]) -> Vec<String> {
    let text = latin1(bytes);
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("\nstream\n") {
        let body = &rest[at + 8..];
        let end = body.find("\nendstream").expect("an end of stream");
        out.push(body[..end].to_owned());
        rest = &body[end..];
    }
    out
}

/// The operands of every operator `op` in a stream, as numbers.
fn operands(stream: &str, op: &str) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    for line in stream.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if let Some(at) = tokens.iter().position(|t| *t == op) {
            let numbers: Vec<f64> = tokens[..at]
                .iter()
                .rev()
                .map_while(|t| t.parse::<f64>().ok())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            out.push(numbers);
        }
    }
    out
}

/// The strings shown with `Tj`, as `WinAnsi` text (octal escapes undone).
fn shown(stream: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in stream.lines() {
        let Some(line) = line.trim().strip_suffix("Tj") else {
            continue;
        };
        let line = line.trim();
        let inner = &line[1..line.len() - 1];
        let b = inner.as_bytes();
        let mut s = String::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' {
                if b[i + 1].is_ascii_digit() {
                    let v = u32::from(b[i + 1] - b'0') * 64
                        + u32::from(b[i + 2] - b'0') * 8
                        + u32::from(b[i + 3] - b'0');
                    s.push(char::from_u32(v).expect("a char"));
                    i += 4;
                } else {
                    s.push(char::from(b[i + 1]));
                    i += 2;
                }
            } else {
                s.push(char::from(b[i]));
                i += 1;
            }
        }
        out.push(s);
    }
    out
}

/// The box of every page.
fn media_boxes(bytes: &[u8]) -> Vec<Vec<f64>> {
    let text = latin1(bytes);
    let numbers = |after: &str| -> Vec<f64> {
        let inside = after.split(['[', ']']).nth(1).expect("the box");
        let all = inside.split_whitespace();
        all.map(|n| n.parse().expect("a number")).collect()
    };
    text.split("/MediaBox").skip(1).map(numbers).collect()
}

fn page_count(bytes: &[u8]) -> usize {
    let text = latin1(bytes);
    text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count()
}

#[test]
fn the_sizes_of_the_pages_are_exact() {
    let parts = Parts::new(&[("Davanti", 300.0, 400.0), ("Dietro", 250.0, 380.0)]);
    for (paper, w, h) in [
        (Paper::A4Tiled, 595.276, 841.890),
        (Paper::A0, 2383.937, 3370.394),
    ] {
        let printed = print(&parts, paper, "Gonna");
        let boxes = media_boxes(&printed.bytes);
        assert_eq!(boxes.len(), printed.sheet.pages.len() + 1);
        for (k, media) in boxes.iter().enumerate() {
            // The cover is always A4.
            let (w, h) = if k == 0 { (595.276, 841.890) } else { (w, h) };
            assert_eq!(media.len(), 4);
            assert!(media[0].abs() < 1e-9 && media[1].abs() < 1e-9);
            assert!((media[2] - w).abs() < 0.01, "{paper:?} {k} {media:?}");
            assert!((media[3] - h).abs() < 0.01, "{paper:?} {k} {media:?}");
        }
        assert_eq!(
            page_count(&printed.bytes),
            printed.sheet.pages.len() + 1,
            "{paper:?}"
        );
        assert_eq!(streams(&printed.bytes).len(), printed.sheet.pages.len() + 1);
        assert!(printed.bytes.starts_with(b"%PDF-"));
        assert!(printed.bytes.trim_ascii_end().ends_with(b"%%EOF"));
    }
    // The A4 print of pieces that big is across several sheets.
    assert!(print(&parts, Paper::A4Tiled, "x").sheet.pages.len() > 4);
}

#[test]
fn the_test_square_is_a_hundred_millimetres() {
    let parts = Parts::new(&[("Davanti", 150.0, 200.0)]);
    for paper in [Paper::A4Tiled, Paper::A0] {
        let printed = print(&parts, paper, "Gonna");
        let cover = &streams(&printed.bytes)[0];
        let squares: Vec<_> = operands(cover, "re")
            .into_iter()
            .filter(|r| r.len() == 4 && (r[2] - r[3]).abs() < 1e-6 && r[2] > 200.0)
            .collect();
        assert_eq!(squares.len(), 1, "{paper:?}");
        assert!((squares[0][2] - 283.465).abs() < 0.01, "{:?}", squares[0]);
        let said = shown(cover).join("\n");
        assert!(
            said.contains(
                "Stampa al 100% (dimensioni reali), senza adattare alla pagina. Misura questo"
            ) || said.contains("Stampa al 100% (dimensioni reali), senza adattare alla pagina."),
            "{said}"
        );
        assert!(said.contains("10 cm per lato."), "{said}");
    }
}

#[test]
fn the_same_inputs_give_the_same_bytes() {
    let parts = Parts::new(&[("Davanti", 300.0, 400.0), ("Dietro", 120.0, 90.0)]);
    let a = print(&parts, Paper::A4Tiled, "Gonna");
    let b = print(&parts, Paper::A4Tiled, "Gonna");
    assert_eq!(a.bytes, b.bytes);
    // A buffer that has been used gives the same file.
    let pieces = parts.pieces();
    let mut again = vec![1, 2, 3];
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Gonna",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    write_pdf(
        &pieces,
        &seam_table([200.0, 200.4]),
        &a.sheet,
        &meta,
        &mut again,
    )
    .expect("a pdf");
    assert_eq!(a.bytes, again);
    // Nothing that varies: no date, no identifier.
    let text = latin1(&a.bytes);
    for forbidden in ["/CreationDate", "/ModDate", "/ID", "/Producer"] {
        assert!(!text.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn the_accents_read() {
    let parts = Parts::new(&[("Pi\u{F9} \u{E8} \u{E0} Gi\u{F2}", 150.0, 200.0)]);
    let printed = print(&parts, Paper::A4Tiled, "Gonna \u{E8} pi\u{F9}");
    let all = streams(&printed.bytes);
    let said: Vec<String> = all.iter().flat_map(|s| shown(s)).collect();
    assert!(
        said.iter().any(|s| s == "Pi\u{F9} \u{E8} \u{E0} Gi\u{F2}"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|s| s.starts_with("Tagliare 2: uno in specchio"))
    );
    assert!(
        said.iter().any(|s| s == "Gonna \u{E8} pi\u{F9}"),
        "{said:?}"
    );
    // The font says the encoding.
    let text = latin1(&printed.bytes);
    assert!(text.contains("/Encoding /WinAnsiEncoding"));
    assert!(text.contains("/BaseFont /Helvetica"));
    // The cover lists the seam, the sheets carry the label.
    let cover = shown(&all[0]).join("\n");
    assert!(cover.contains("con"), "{cover}");
    assert!(
        cover.contains("foglio") || cover.contains("fogli"),
        "{cover}"
    );
    let first = shown(&all[1]).join("\n");
    assert!(first.contains("A1 \u{B7} foglio 1 di"), "{first}");
}

/// Every point of every cutting line is on a page, where scale 1:1 puts it.
#[test]
fn every_point_of_the_cutting_lines_is_on_a_page() {
    let parts = Parts::new(&[("Davanti", 300.0, 400.0), ("Dietro", 250.0, 380.0)]);
    for paper in [Paper::A4Tiled, Paper::A0] {
        let printed = print(&parts, paper, "Gonna");
        let all = streams(&printed.bytes);
        let (border, height) = (paper.border_mm(), paper.page_mm().y);
        let mut drawn: Vec<Vec<(f64, f64)>> = Vec::new();
        for page in &all[1..] {
            let mut points = Vec::new();
            for op in ["m", "l"] {
                for v in operands(page, op) {
                    assert_eq!(v.len(), 2, "{op}");
                    points.push((v[0], v[1]));
                }
            }
            drawn.push(points);
        }
        let items = parts.pieces();
        for (i, (piece, at)) in items.iter().zip(&printed.sheet.at).enumerate() {
            for p in &piece.cut_line.points {
                let q = printed.sheet.turn[i].apply(*p) + *at;
                let on_page = printed
                    .sheet
                    .pages
                    .iter()
                    .position(|g| q.cmpge(g.min - 1e-6).all() && q.cmple(g.max + 1e-6).all())
                    .expect("a page for the point");
                let (x, y) = (
                    (q.x - printed.sheet.pages[on_page].min.x + border) * PT,
                    (height - (q.y - printed.sheet.pages[on_page].min.y + border)) * PT,
                );
                assert!(
                    drawn[on_page]
                        .iter()
                        .any(|d| (d.0 - x).abs() < 0.01 && (d.1 - y).abs() < 0.01),
                    "{paper:?}: {p:?} is not at ({x}, {y}) on page {on_page}"
                );
            }
        }
    }
    let _ = PIECE_GAP_MM;
}

#[test]
fn nothing_to_print_is_a_cover() {
    let parts = Parts::new(&[]);
    for paper in [Paper::A4Tiled, Paper::A0] {
        let printed = print(&parts, paper, "Vuoto");
        assert_eq!(page_count(&printed.bytes), 1);
        assert!(printed.bytes.starts_with(b"%PDF-"));
    }
}

#[test]
fn a_layout_of_other_pieces_is_refused() {
    let parts = Parts::new(&[("A", 100.0, 100.0), ("B", 100.0, 100.0)]);
    let pieces = parts.pieces();
    let sheet = Sheet::new();
    let meta = PrintMeta {
        lang: Lang::It,
        title: "x",
        size_label: "y",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut out = Vec::new();
    assert_eq!(
        write_pdf(&pieces, &SeamTable::default(), &sheet, &meta, &mut out),
        Err(PdfError::LayoutMismatch {
            pieces: 2,
            places: 0
        })
    );
}

#[test]
fn points_that_are_not_numbers_are_left_out() {
    let mut parts = Parts::new(&[("A", 100.0, 100.0)]);
    parts.items[0].1.points[2] = DVec2::new(f64::NAN, 0.0);
    parts.items[0].1.label_at = DVec2::new(f64::INFINITY, 0.0);
    parts.items[0].3[0].from = DVec2::NAN;
    let pieces = parts.pieces();
    let mut sheet = Sheet::new();
    layout(
        &pieces,
        Paper::A4Tiled,
        &mut SheetWorkspace::new(),
        &mut sheet,
    )
    .expect("a layout");
    let meta = PrintMeta {
        lang: Lang::It,
        title: "x",
        size_label: "y",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut out = Vec::new();
    write_pdf(&pieces, &SeamTable::default(), &sheet, &meta, &mut out).expect("a pdf");
    assert!(!latin1(&out).contains("NaN"));
}

#[test]
fn names_in_other_scripts_do_not_become_question_marks() {
    let parts = Parts::new(&[
        ("\u{141}\u{F3}d\u{17A} \u{15E}ar\u{131}", 150.0, 200.0),
        (
            "\u{41F}\u{440}\u{438}\u{432}\u{435}\u{442} \u{6771}\u{4EAC}",
            150.0,
            200.0,
        ),
        ("Gonna \u{1F457} lunga", 150.0, 200.0),
        ("Stra\u{DF}e \u{10C}esk\u{FD}", 150.0, 200.0),
    ]);
    let printed = print(&parts, Paper::A4Tiled, "\u{30B9}\u{30AB}\u{30FC}\u{30C8}");
    let all = streams(&printed.bytes);
    let said: Vec<String> = all.iter().flat_map(|s| shown(s)).collect();
    // What can be written is written as the letter it is made of.
    assert!(said.iter().any(|s| s == "L\u{F3}dz Sari"), "{said:?}");
    assert!(said.iter().any(|s| s == "Gonna lunga"), "{said:?}");
    assert!(
        said.iter().any(|s| s == "Stra\u{DF}e Cesk\u{FD}"),
        "{said:?}"
    );
    // A name of nothing legible is a name, not a row of question marks (cover, sheets, seams).
    // The piece is the second of the list: "Pezzo 2", as the UI says it. A title all in
    // another script is "Cartamodello".
    assert!(said.iter().any(|s| s == "Pezzo 2"), "{said:?}");
    assert!(said.iter().all(|s| !s.contains("??")), "{said:?}");
    assert!(said.iter().any(|s| s.starts_with("Pezzo 2: ")), "{said:?}");
    assert!(
        said.iter()
            .any(|s| s.contains(" con Pezzo 2: ") || s.starts_with("Pezzo 2 con ")),
        "{said:?}"
    );
    assert!(said.iter().any(|s| s == "Cartamodello"), "{said:?}");
}

#[test]
fn a_name_in_no_latin_letter_is_the_piece_n() {
    let parts = Parts::new(&[
        ("Davanti", 150.0, 200.0),
        ("Dietro", 150.0, 200.0),
        ("\u{41F}\u{440}\u{438}\u{432}\u{435}\u{442}", 150.0, 200.0),
        ("", 150.0, 200.0),
    ]);
    let printed = print(&parts, Paper::A4Tiled, "x");
    let said: Vec<String> = streams(&printed.bytes)
        .iter()
        .flat_map(|s| shown(s))
        .collect();
    assert!(said.iter().any(|s| s == "Pezzo 3"), "{said:?}");
    assert!(said.iter().any(|s| s == "Pezzo 3: tagliare 1"), "{said:?}");
    assert!(said.iter().any(|s| s == "Pezzo 4"), "{said:?}");
    assert!(said.iter().any(|s| s == "Davanti"), "{said:?}");
}

/// On A0 a piece turned is the same piece: all its lines, notch, grain and writing are there,
/// the texts along its own x axis, which now runs down the sheet.
#[test]
fn a_turned_piece_is_drawn_whole_and_its_texts_turn_with_it() {
    let parts = Parts::new(&[("Davanti", 440.0, 680.0), ("Dietro", 440.0, 680.0)]);
    let printed = print(&parts, Paper::A0, "Gonna");
    assert_eq!(printed.sheet.pages.len(), 1);
    assert!(printed.sheet.turn.iter().all(|&t| t == Turn::Quarter));
    let page = &streams(&printed.bytes)[1];
    // The name is written down the sheet: matrix 0 -1 1 0 (the text turned clockwise).
    let tms = operands(page, "Tm");
    let name = tms
        .iter()
        .filter(|m| m.len() == 6 && m[0].abs() < 1e-6 && (m[1] + 1.0).abs() < 1e-6)
        .count();
    assert!(name >= 4, "{name} texts along the piece: {tms:?}");
    // The sheet's own label is not turned.
    let said = shown(page).join("\n");
    assert!(said.contains("A1 \u{B7} foglio 1 di 1"), "{said}");
    assert!(
        said.contains("Davanti") && said.contains("Dietro"),
        "{said}"
    );
    assert!(said.contains("drittofilo"), "{said}");
    assert!(said.contains("Tagliare 2: uno in specchio"), "{said}");
    // The grain, as a segment, is where the turned piece puts it: its two ends.
    let height = Paper::A0.page_mm().y;
    let border = Paper::A0.border_mm();
    let items = parts.pieces();
    let mut lines: Vec<Vec<f64>> = operands(page, "l");
    lines.extend(operands(page, "m"));
    for (i, piece) in items.iter().enumerate() {
        for g in piece.cut_line.grain {
            let q = printed.sheet.turn[i].apply(g) + printed.sheet.at[i];
            let (x, y) = ((q.x + border) * PT, (height - (q.y + border)) * PT);
            assert!(
                lines
                    .iter()
                    .any(|d| (d[0] - x).abs() < 0.01 && (d[1] - y).abs() < 0.01),
                "grain end of piece {i} is not at ({x}, {y})"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// The centre of the garment (M3-T18)
// ---------------------------------------------------------------------------------------

use mou_pattern::outline::CentreKind;
use mou_pattern::sheet::{CentreSide, PrintCentre};

/// Half of a rectangle `w` by `h` whose left edge (edge 0) is on the centre; the cutting line
/// is 10 mm out all round but there, where it goes on the fold when `fold` is true.
fn half(w: f64, h: f64, fold: bool) -> (PatternPiece, CutLine) {
    let edge = |arc: u32, from: u32| PatternEdge {
        arc,
        curve: arc,
        kind: RimKind::Free,
        line: from..from + 2,
        len_mm: 1.0,
    };
    let piece = PatternPiece {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, h),
            DVec2::new(w, h),
            DVec2::new(w, 0.0),
            DVec2::new(0.0, 0.0),
        ],
        rim_at: vec![0, 1, 2, 3, 4],
        edges: vec![edge(0, 0), edge(1, 1), edge(2, 2), edge(3, 3)],
        bbox: [DVec2::ZERO, DVec2::new(w, h)],
        grain: [DVec2::new(w / 2.0, h - 20.0), DVec2::new(w / 2.0, 20.0)],
        label_at: DVec2::new(w * 0.6, h / 2.0),
        label_room_mm: w.min(h) / 3.0,
        ..PatternPiece::default()
    };
    let m = if fold { 0.0 } else { 10.0 };
    let cut = CutLine {
        points: vec![
            DVec2::new(-m, -10.0),
            DVec2::new(-m, h + 10.0),
            DVec2::new(w + 10.0, h + 10.0),
            DVec2::new(w + 10.0, -10.0),
            DVec2::new(-m, -10.0),
        ],
        bbox: [DVec2::new(-m, -10.0), DVec2::new(w + 10.0, h + 10.0)],
        grain: piece.grain,
        darts: Vec::new(),
        fold: fold.then(|| [DVec2::new(0.0, -10.0), DVec2::new(0.0, h + 10.0)]),
    };
    (piece, cut)
}

/// One half piece with its left edge on a centre of `kind`, printed on `paper`.
fn print_half(kind: CentreKind, side: CentreSide, paper: Paper, w: f64, h: f64) -> Printed {
    let (piece, cut) = half(w, h, kind == CentreKind::Fold);
    let centre = [Some(PrintCentre { kind, side }), None, None, None];
    let pieces = [PrintPiece {
        piece: &piece,
        cut_line: &cut,
        notches: &[],
        name: "Davanti",
        mirrored_pair: false,
        centre: &centre,
        gather: &[],
    }];
    let mut sheet = Sheet::new();
    layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let mut bytes = Vec::new();
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Corpetto",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut table = SeamTable::default();
    if kind == CentreKind::Seam {
        let side = |twin| SeamSide {
            piece: 0,
            edge: 0,
            reversed: false,
            twin,
        };
        table.seams.push(Seam {
            arc: 0,
            curve: 0,
            kind: SeamKind::Join,
            sides: [side(false), side(true)],
            label: 0,
            len_mm: [h, h],
            fullness: [1.0; 2],
            run: 0,
        });
    }
    write_pdf(&pieces, &table, &sheet, &meta, &mut bytes).expect("a pdf");
    Printed { bytes, sheet }
}

const EM_DASH: char = '\u{97}';

/// The text of every `Tj`, with the matrix it is set with.
fn texts_with_matrix(stream: &str) -> Vec<(String, Vec<f64>)> {
    let tms = operands(stream, "Tm");
    let said = shown(stream);
    assert_eq!(tms.len(), said.len());
    said.into_iter().zip(tms).collect()
}

#[test]
fn a_half_on_the_fold_has_the_line_of_the_fold_where_the_fold_is() {
    let (w, h) = (100.0, 150.0);
    let printed = print_half(CentreKind::Fold, CentreSide::Front, Paper::A4Tiled, w, h);
    assert_eq!(printed.sheet.pages.len(), 1);
    let page = &streams(&printed.bytes)[1];
    let lines: Vec<&str> = page.lines().collect();
    // The dash and dot, as the pattern of the fold: 14, 3, a dot, 3 mm.
    let at = lines
        .iter()
        .position(|l| l.starts_with('[') && l.contains("0.028"))
        .unwrap_or_else(|| panic!("no dash and dot in\n{page}"));
    let nums: Vec<f64> = lines[at]
        .split([' ', '[', ']'])
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();
    for (got, want) in nums.iter().zip([14.0, 3.0, 0.01, 3.0]) {
        assert!((got - want * PT).abs() < 0.001, "{nums:?}");
    }
    // It is 0.5 mm wide and it goes from the first to the last point of the stretch of the
    // cutting line on the fold, at the scale of the sheet.
    let width: f64 = lines[..at]
        .iter()
        .rev()
        .find_map(|l| l.strip_suffix(" w").and_then(|n| n.parse().ok()))
        .expect("a width");
    assert!((width - 0.5 * PT).abs() < 0.001, "{width}");
    let m = operands(lines[at + 1], "m");
    let l = operands(lines[at + 2], "l");
    let (m, l) = (&m[0], &l[0]);
    let to_pt = |p: DVec2| {
        let q = p + printed.sheet.at[0];
        ((q.x + 8.0) * PT, (297.0 - (q.y + 8.0)) * PT)
    };
    let (a, b) = (
        to_pt(DVec2::new(0.0, -10.0)),
        to_pt(DVec2::new(0.0, h + 10.0)),
    );
    assert!(
        (m[0] - a.0).abs() < 0.002 && (m[1] - a.1).abs() < 0.002,
        "{m:?} {a:?}"
    );
    assert!(
        (l[0] - b.0).abs() < 0.002 && (l[1] - b.1).abs() < 0.002,
        "{l:?} {b:?}"
    );
    // Nothing is sewn or cut along the fold: the seam line and the cutting line are open
    // paths that leave the fold and come back to it, each stroked in one go.
    for (width, first, last) in [
        (CUT_PT, DVec2::new(0.0, h + 10.0), DVec2::new(0.0, -10.0)),
        (0.2 * PT, DVec2::new(0.0, h), DVec2::ZERO),
    ] {
        let at = lines
            .iter()
            .position(|l| {
                l.strip_suffix(" w")
                    .and_then(|n| n.parse::<f64>().ok())
                    .is_some_and(|n| (n - width).abs() < 0.001)
            })
            .expect("a width");
        // Up to and including the line that ends in `S`.
        let mut points = Vec::new();
        for l in lines[at + 1..].iter().filter(|l| !l.ends_with(" d")) {
            points.extend(
                operands(l, "m")
                    .into_iter()
                    .chain(operands(l, "l"))
                    .map(|p| (p[0], p[1])),
            );
            if l.ends_with(" S") || *l == "S" {
                break;
            }
        }
        assert_eq!(points.len(), 4, "{points:?}");
        let (p, q) = (to_pt(first), to_pt(last));
        assert!((points[0].0 - p.0).abs() < 0.002 && (points[0].1 - p.1).abs() < 0.002);
        assert!((points[3].0 - q.0).abs() < 0.002 && (points[3].1 - q.1).abs() < 0.002);
    }
}

#[test]
fn a_half_on_the_fold_says_so() {
    let printed = print_half(
        CentreKind::Fold,
        CentreSide::Front,
        Paper::A4Tiled,
        100.0,
        150.0,
    );
    let streams = streams(&printed.bytes);
    let sheet = shown(&streams[1]);
    let line = format!("CENTRO DAVANTI {EM_DASH} sulla piega del tessuto");
    assert!(sheet.contains(&line), "{sheet:?}");
    assert!(
        sheet
            .iter()
            .any(|s| s.starts_with("Tagliare 1 sulla piega")),
        "{sheet:?}"
    );
    assert!(!sheet.iter().any(|s| s.contains("uno in specchio")));
    // The line is written along the fold, upright, reading upwards.
    let (_, tm) = texts_with_matrix(&streams[1])
        .into_iter()
        .find(|(s, _)| *s == line)
        .expect("the writing");
    assert!(tm[0].abs() < 1e-6 && (tm[1] - 1.0).abs() < 1e-6, "{tm:?}");
    // The symbol: two arrow heads, besides the grain line's.
    let heads = streams[1].lines().filter(|l| l.ends_with("l f")).count();
    assert_eq!(
        heads,
        2 + 2,
        "the grain line's arrows and those of the symbol"
    );
    let cover = shown(&streams[0]).join(" ");
    assert!(cover.contains("tagliare 1 sulla piega"), "{cover}");
    assert!(
        cover.contains("tagliando ottieni il pezzo intero"),
        "{cover}"
    );
    // The back says the back.
    let back = print_half(
        CentreKind::Fold,
        CentreSide::Back,
        Paper::A4Tiled,
        100.0,
        150.0,
    );
    let said = shown(&crate::streams(&back.bytes)[1]);
    assert!(said.contains(&format!("CENTRO DIETRO {EM_DASH} sulla piega del tessuto")));
}

#[test]
fn the_writing_of_the_centre_is_in_the_printable_area_and_clear_of_the_rest() {
    for paper in [Paper::A4Tiled, Paper::A0] {
        for (w, h) in [(100.0, 150.0), (180.0, 260.0), (60.0, 90.0), (300.0, 500.0)] {
            let printed = print_half(CentreKind::Fold, CentreSide::Front, paper, w, h);
            let line = format!("CENTRO DAVANTI {EM_DASH} sulla piega del tessuto");
            let short = "CENTRO DAVANTI".to_owned();
            let mut found = 0;
            for (n, page) in printed.sheet.pages.iter().enumerate() {
                let stream = &streams(&printed.bytes)[n + 1];
                for (s, tm) in texts_with_matrix(stream) {
                    if s != line && s != short {
                        continue;
                    }
                    found += 1;
                    // In pt on the page: inside the printable area.
                    let b = paper.border_mm() * PT;
                    let size = paper.page_mm() * PT;
                    assert!(
                        tm[4] > b && tm[4] < size.x - b && tm[5] > b && tm[5] < size.y - b,
                        "{paper:?} {w}x{h}: {tm:?}"
                    );
                    let _ = page;
                }
            }
            // Written whole on one sheet, and only once.
            assert_eq!(found, 1, "{paper:?} {w}x{h}");
        }
    }
}

#[test]
fn a_sewn_centre_is_named_along_its_edge() {
    let printed = print_half(
        CentreKind::Seam,
        CentreSide::Front,
        Paper::A4Tiled,
        100.0,
        150.0,
    );
    let all = streams(&printed.bytes);
    let sheet = shown(&all[1]);
    assert!(
        sheet.contains(&format!("CENTRO DAVANTI {EM_DASH} cucitura")),
        "{sheet:?}"
    );
    assert!(
        sheet
            .iter()
            .any(|s| s.starts_with("Tagliare 2: uno in specchio")),
        "{sheet:?}"
    );
    // No fold line is drawn.
    assert!(!all[1].contains("0.028"), "a fold line on a sewn centre");
    let cover = shown(&all[0]).join("\n");
    assert!(
        cover.contains("Davanti con la sua copia in specchio"),
        "{cover}"
    );
    assert!(!cover.contains("tagliando ottieni"), "{cover}");
}

#[test]
fn an_open_centre_is_named_and_the_cover_says_it_stays_open() {
    let printed = print_half(
        CentreKind::Open,
        CentreSide::Back,
        Paper::A4Tiled,
        100.0,
        150.0,
    );
    let all = streams(&printed.bytes);
    let sheet = shown(&all[1]);
    assert!(
        sheet.contains(&format!("CENTRO DIETRO {EM_DASH} aperto")),
        "{sheet:?}"
    );
    assert!(
        sheet.iter().any(|s| s.starts_with("Tagliare 1")),
        "{sheet:?}"
    );
    let cover = shown(&all[0]).join(" ");
    assert!(cover.contains("il centro dietro resta aperto"), "{cover}");
    assert!(!all[1].contains("0.028"));
}

#[test]
fn a_half_on_the_fold_turned_on_the_a0_sheet_turns_all_its_marks() {
    // Two big halves: the layout turns them to save a sheet.
    let (piece, cut) = half(440.0, 680.0, true);
    let centre = [
        Some(PrintCentre {
            kind: CentreKind::Fold,
            side: CentreSide::Front,
        }),
        None,
        None,
        None,
    ];
    let item = |name| PrintPiece {
        piece: &piece,
        cut_line: &cut,
        notches: &[],
        name,
        mirrored_pair: false,
        centre: &centre,
        gather: &[],
    };
    let pieces = [item("Davanti"), item("Dietro")];
    let mut sheet = Sheet::new();
    layout(&pieces, Paper::A0, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    assert!(
        sheet.turn.iter().all(|&t| t == Turn::Quarter),
        "{:?}",
        sheet.turn
    );
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Corpetto",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut bytes = Vec::new();
    write_pdf(&pieces, &SeamTable::default(), &sheet, &meta, &mut bytes).expect("a pdf");
    let page = &streams(&bytes)[1];
    let line = format!("CENTRO DAVANTI {EM_DASH} sulla piega del tessuto");
    let tms: Vec<Vec<f64>> = texts_with_matrix(page)
        .into_iter()
        .filter(|(s, _)| *s == line)
        .map(|(_, t)| t)
        .collect();
    assert_eq!(tms.len(), 2);
    // The fold is along the piece's y, which the quarter turn lays along the sheet's x: the
    // writing is horizontal and upright.
    for tm in &tms {
        assert!((tm[0] - 1.0).abs() < 1e-6 && tm[1].abs() < 1e-6, "{tm:?}");
    }
    // The dash and dot goes along x, from the turned first point to the turned last.
    let height = Paper::A0.page_mm().y;
    let to_pt = |i: usize, p: DVec2| {
        let q = sheet.turn[i].apply(p) + sheet.at[i];
        ((q.x + 10.0) * PT, (height - (q.y + 10.0)) * PT)
    };
    let dashed: Vec<usize> = page
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with('[') && l.contains("0.028"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(dashed.len(), 2);
    let lines: Vec<&str> = page.lines().collect();
    for (i, at) in dashed.into_iter().enumerate() {
        let m = &operands(lines[at + 1], "m")[0];
        let l = &operands(lines[at + 2], "l")[0];
        let (a, b) = (
            to_pt(i, DVec2::new(0.0, -10.0)),
            to_pt(i, DVec2::new(0.0, 690.0)),
        );
        assert!(
            (m[0] - a.0).abs() < 0.002 && (m[1] - a.1).abs() < 0.002,
            "{m:?} {a:?}"
        );
        assert!(
            (l[0] - b.0).abs() < 0.002 && (l[1] - b.1).abs() < 0.002,
            "{l:?} {b:?}"
        );
    }
    // Same bytes again.
    let mut again = Vec::new();
    write_pdf(&pieces, &SeamTable::default(), &sheet, &meta, &mut again).expect("a pdf");
    assert_eq!(bytes, again);
}

#[test]
fn the_fold_prints_the_same_bytes_every_time() {
    for kind in [CentreKind::Fold, CentreKind::Seam, CentreKind::Open] {
        let a = print_half(kind, CentreSide::Front, Paper::A4Tiled, 100.0, 150.0);
        let b = print_half(kind, CentreSide::Front, Paper::A4Tiled, 100.0, 150.0);
        assert_eq!(a.bytes, b.bytes, "{kind:?}");
    }
}

#[test]
fn a_piece_with_no_centre_prints_as_before() {
    // The same piece with an empty slice, and with a slice of `None`: the same bytes.
    let parts = Parts::new(&[("Davanti", 150.0, 200.0), ("Dietro", 120.0, 90.0)]);
    let plain = print(&parts, Paper::A4Tiled, "Gonna");
    let nones = [None; 1];
    let pieces: Vec<PrintPiece<'_>> = parts
        .pieces()
        .into_iter()
        .map(|p| PrintPiece {
            centre: &nones,
            gather: &[],
            ..p
        })
        .collect();
    let mut bytes = Vec::new();
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Gonna",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    write_pdf(
        &pieces,
        &seam_table([200.0, 200.4]),
        &plain.sheet,
        &meta,
        &mut bytes,
    )
    .expect("a pdf");
    assert_eq!(bytes, plain.bytes);
    assert!(!latin1(&bytes).contains("CENTRO"));
}

fn print_gathered(len: [f64; 2], fullness: [f64; 2]) -> Printed {
    let parts = Parts::new(&[("Davanti", 150.0, 200.0), ("Dietro", 120.0, 90.0)]);
    let pieces = parts.pieces();
    let mut sheet = Sheet::new();
    layout(
        &pieces,
        Paper::A4Tiled,
        &mut SheetWorkspace::new(),
        &mut sheet,
    )
    .expect("a layout");
    let mut table = seam_table(len);
    table.seams[0].fullness = fullness;
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Gonna",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut bytes = Vec::new();
    write_pdf(&pieces, &table, &sheet, &meta, &mut bytes).expect("a pdf");
    Printed { bytes, sheet }
}

fn all_text(p: &Printed) -> Vec<String> {
    streams(&p.bytes).iter().flat_map(|s| shown(s)).collect()
}

#[test]
fn a_gathered_side_says_so_on_the_edge_and_on_the_cover() {
    let p = print_gathered([420.0, 280.0], [1.5, 1.0]);
    let text = all_text(&p);
    let words = text
        .iter()
        .filter(|t| t.contains("arricciare da 420,0 a 280,0 mm"))
        .count();
    // On the cover and at least once on the edge of the piece.
    assert!(words >= 2, "{text:?}");
    assert!(text.iter().any(|t| t.contains("Bordo ondulato")));
    assert!(!text.iter().any(|t| t.contains("molleggiare da")));
    // The line of the cover has not the plain "X e Y mm".
    assert!(!text.iter().any(|t| t.contains("420,0 e 280,0")));
}

#[test]
fn a_gathered_side_is_on_the_piece_it_belongs_to() {
    // Side 1 is gathered: the words are on piece 1, not on piece 0.
    let a = print_gathered([280.0, 420.0], [1.0, 1.5]);
    let b = print_gathered([420.0, 280.0], [1.5, 1.0]);
    assert_ne!(a.bytes, b.bytes);
    assert!(
        all_text(&a)
            .iter()
            .any(|t| t == "arricciare da 420,0 a 280,0 mm")
    );
}

#[test]
fn a_slight_ratio_is_eased() {
    let p = print_gathered([294.0, 280.0], [1.05, 1.0]);
    let text = all_text(&p);
    assert!(
        text.iter().any(|t| t == "molleggiare da 294,0 a 280,0 mm"),
        "{text:?}"
    );
    assert!(!text.iter().any(|t| t.contains("arricciare")));
}

#[test]
fn without_gathers_there_is_no_wave_no_words_and_the_same_bytes() {
    let plain = print_gathered([200.0, 200.4], [1.0, 1.0]);
    // The same ratio on both sides is not a gather.
    let same = print_gathered([200.0, 200.4], [1.3, 1.3]);
    assert_eq!(plain.bytes, same.bytes);
    let text = all_text(&plain);
    assert!(
        !text
            .iter()
            .any(|t| t.contains("arriccia") || t.contains("molleggia"))
    );
    assert!(!text.iter().any(|t| t.contains("Bordo ondulato")));
    assert!(
        text.iter()
            .any(|t| t == "200,0 e 200,4 mm" || t.contains("200,0 e 200,4 mm"))
    );
}

/// One piece with its single edge free and `gather` on it, no seam (M3-T26b).
fn print_free_gather(gather: &[Option<PrintGather>]) -> Printed {
    let parts = Parts::new(&[("Davanti", 150.0, 200.0)]);
    let mut pieces = parts.pieces();
    pieces[0].gather = gather;
    let mut sheet = Sheet::new();
    layout(
        &pieces,
        Paper::A4Tiled,
        &mut SheetWorkspace::new(),
        &mut sheet,
    )
    .expect("a layout");
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Gonna",
        size_label: "Taglia 44",
        body: &[],
        hem: false,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &Zips::NONE,
        slits: &Zips::NONE,
        bands: &Bands::NONE,
        facings: &Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut bytes = Vec::new();
    write_pdf(&pieces, &SeamTable::default(), &sheet, &meta, &mut bytes).expect("a pdf");
    Printed { bytes, sheet }
}

#[test]
fn a_gathered_free_edge_says_so_on_the_edge_and_on_the_cover() {
    let g = PrintGather {
        from_mm: 630.0,
        to_mm: 420.0,
        ease: false,
    };
    let p = print_free_gather(&[Some(g)]);
    let text = all_text(&p);
    // On the edge, the words alone.
    assert!(
        text.iter().any(|t| t == "arricciare da 630,0 a 420,0 mm"),
        "{text:?}"
    );
    // On the cover, in the list of the pieces.
    assert!(
        text.iter().any(
            |t| t.starts_with("Davanti: bordo libero ondulato, arricciare da 630,0 a 420,0 mm")
        ),
        "{text:?}"
    );
    assert!(!text.iter().any(|t| t.contains("molleggiare")));
    // The edge is a wave: not the bytes of the plain piece.
    assert_ne!(p.bytes, print_free_gather(&[]).bytes);
}

#[test]
fn a_slightly_opened_free_edge_is_eased() {
    let g = PrintGather {
        from_mm: 441.0,
        to_mm: 420.0,
        ease: true,
    };
    let text = all_text(&print_free_gather(&[Some(g)]));
    assert!(
        text.iter().any(|t| t == "molleggiare da 441,0 a 420,0 mm"),
        "{text:?}"
    );
    assert!(!text.iter().any(|t| t.contains("arricciare")));
}

#[test]
fn a_piece_with_no_free_gather_prints_as_before() {
    let plain = print_free_gather(&[]);
    assert_eq!(plain.bytes, print_free_gather(&[None]).bytes);
    let text = all_text(&plain);
    assert!(
        !text
            .iter()
            .any(|t| t.contains("arriccia") || t.contains("molleggia") || t.contains("ondulato"))
    );
}

/// The white ground of the names on a page, in the plane of the sheets: smallest and largest
/// corner.
fn name_grounds(stream: &str, min: DVec2, paper: Paper) -> Vec<[DVec2; 2]> {
    let lines: Vec<&str> = stream.lines().collect();
    let filled: String = lines
        .windows(2)
        .filter(|w| w[0].ends_with("re") && w[1].trim() == "f" || w[0].ends_with("re f"))
        .flat_map(|w| [w[0], "\n"])
        .collect();
    let to_plane =
        |x: f64, y: f64| DVec2::new(x / PT, paper.page_mm().y - y / PT) - paper.border_mm() + min;
    operands(&filled, "re")
        .iter()
        .map(|r| [to_plane(r[0], r[1] + r[3]), to_plane(r[0] + r[2], r[1])])
        .collect()
}

/// Prints one rectangle with its label at `label`, and returns the sheet and the place of the
/// name on every sheet that shows some of it.
fn named_at(size: DVec2, label: DVec2) -> (Sheet, Vec<[DVec2; 2]>) {
    let mut parts = Parts::new(&[("Davanti", size.x, size.y)]);
    parts.items[0].1.label_at = label;
    let p = print(&parts, Paper::A4Tiled, "Prova");
    let pages = streams(&p.bytes);
    let mut out = Vec::new();
    for (g, page) in p.sheet.pages.iter().zip(&pages[1..]) {
        for b in name_grounds(page, g.min, Paper::A4Tiled) {
            if b[0].cmplt(g.max).all() && b[1].cmpgt(g.min).all() {
                assert!(
                    b[0].cmpge(g.min).all() && b[1].cmple(g.max).all(),
                    "the name is cut by sheet {g:?}: {b:?}"
                );
                out.push(b);
            }
        }
    }
    (p.sheet, out)
}

#[test]
fn a_name_across_two_sheets_moves_onto_one_and_the_others_stay() {
    let size = DVec2::new(340.0, 500.0);
    let middle = |b: [DVec2; 2]| (b[0] + b[1]) / 2.0;
    // Well inside the first sheet: where the label is.
    let label = DVec2::new(100.0, 120.0);
    let (sheet, places) = named_at(size, label);
    assert_eq!(places.len(), 1);
    assert!(middle(places[0]).distance(label + sheet.at[0]) < 0.01);
    // Across the edge of two sheets, of two rows, of four sheets: whole, and not far.
    for label in [
        DVec2::new(174.0, 120.0),
        DVec2::new(100.0, 261.0),
        DVec2::new(174.0, 261.0),
        DVec2::new(160.0, 255.0),
    ] {
        let (sheet, places) = named_at(size, label);
        assert!(!places.is_empty(), "{label}: the name is on a sheet");
        let moved = middle(places[0]).distance(label + sheet.at[0]);
        assert!((1.0..60.0).contains(&moved), "{label}: moved {moved} mm");
    }
}

#[test]
fn a_name_with_no_room_on_one_sheet_stays_where_it_is() {
    // A piece 24 mm wide across two sheets, all of it in the way of the edge: the name does
    // not fit inside the piece anywhere.
    let mut parts = Parts::new(&[("Cinturino davanti", 340.0, 8.0)]);
    parts.items[0].1.label_at = DVec2::new(174.0, 4.0);
    let p = print(&parts, Paper::A4Tiled, "Prova");
    let pages = streams(&p.bytes);
    let ground = name_grounds(&pages[1], p.sheet.pages[0].min, Paper::A4Tiled)[0];
    let middle = (ground[0] + ground[1]) / 2.0;
    assert!(middle.distance(DVec2::new(174.0, 4.0) + p.sheet.at[0]) < 0.01);
}

/// A square of 300 mm with a dart from the top whose tip is at `tip`, the grain line at
/// `grain_x`, printed on A0: the x of the grain line on the sheet, in the frame of the piece,
/// and its ends.
fn grain_with_dart(tip: DVec2, grain_x: f64) -> [DVec2; 2] {
    let (mut piece, mut cut) = rectangle(300.0, 300.0);
    piece.points = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(0.0, 300.0),
        DVec2::new(300.0, 300.0),
        DVec2::new(300.0, 0.0),
        DVec2::new(tip.x + 15.0, 0.0),
        tip,
        DVec2::new(tip.x - 15.0, 0.0),
        DVec2::new(0.0, 0.0),
    ];
    piece.rim_at = (0..8).collect();
    let edge = |arc: u32, kind, line: std::ops::Range<u32>| PatternEdge {
        arc,
        curve: arc,
        kind,
        line,
        len_mm: 1.0,
    };
    piece.edges = vec![
        edge(0, RimKind::Free, 0..5),
        edge(1, RimKind::Dart, 4..6),
        edge(2, RimKind::Dart, 5..7),
        edge(3, RimKind::Free, 6..8),
    ];
    piece.label_at = DVec2::new(170.0, 200.0);
    piece.label_room_mm = 90.0;
    piece.grain = [DVec2::new(grain_x, 290.0), DVec2::new(grain_x, 10.0)];
    cut.grain = piece.grain;
    let parts = Parts {
        items: vec![("Dietro".to_owned(), piece, cut, Vec::new())],
    };
    let p = print(&parts, Paper::A0, "Prova");
    assert_eq!(p.sheet.turn[0], Turn::None);
    // The line of the grain: the one stroke 0.25 mm wide with its arrows.
    let page = &streams(&p.bytes)[1];
    let place = |v: &[f64]| {
        DVec2::new(v[0] / PT, Paper::A0.page_mm().y - v[1] / PT)
            - Paper::A0.border_mm()
            - p.sheet.at[0]
    };
    let (from, to) = (operands(page, "m"), operands(page, "l"));
    let ends: Vec<DVec2> = from.iter().chain(&to).map(|v| place(v)).collect();
    // Upright and long, inside the piece, not a side of it.
    let upright: Vec<DVec2> = ends
        .iter()
        .copied()
        .filter(|a| {
            (5.0..295.0).contains(&a.x)
                && ends
                    .iter()
                    .any(|b| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 100.0)
        })
        .collect();
    // The arrows at its ends are shorter: the line is from the lowest point to the highest.
    let by_height = |a: &&DVec2, b: &&DVec2| a.y.total_cmp(&b.y);
    let high = upright.iter().min_by(by_height).expect("a grain line");
    let low = upright.iter().max_by(by_height).expect("a grain line");
    [*low, *high]
}

#[test]
fn the_grain_line_leaves_a_dart_and_stays_where_nothing_is_in_the_way() {
    // The dart is far: the line is where it was.
    let [low, high] = grain_with_dart(DVec2::new(250.0, 120.0), 125.0);
    assert!(low.distance(DVec2::new(125.0, 290.0)) < 0.01);
    assert!(high.distance(DVec2::new(125.0, 10.0)) < 0.01);
    // On the tip of the dart: to the side, still upright, clear of the tip.
    let [low, high] = grain_with_dart(DVec2::new(125.0, 120.0), 125.0);
    assert!((low.x - high.x).abs() < 0.01);
    let moved = (low.x - 125.0).abs();
    assert!((4.0..30.0).contains(&moved), "moved {moved} mm");
}

/// The texts of the pages before the sheets.
fn cover_pages(printed: &Printed) -> Vec<Vec<String>> {
    let all = streams(&printed.bytes);
    let count = all.len() - printed.sheet.pages.len();
    all[..count].iter().map(|page| shown(page)).collect()
}

/// A cover with more to say than two pages of A4 hold goes on on others: none past the
/// bottom of a page. That of A0 is on pages of A4 too, with the same lines in the same order from
/// the pieces on.
#[test]
fn a_long_cover_takes_the_pages_it_needs() {
    let names: Vec<String> = (0..50)
        .map(|k| format!("Pannello con un nome lungo di prova, numero {k:02}"))
        .collect();
    let boxes: Vec<(&str, f64, f64)> = names.iter().map(|n| (n.as_str(), 30.0, 40.0)).collect();
    let parts = Parts::new(&boxes);
    let mut seams = SeamTable::default();
    for (k, piece) in (0..49_u32).enumerate() {
        let mut seam = seam_table([100.0 + f64::from(piece), 100.0 + f64::from(piece)]).seams[0];
        seam.sides[0].piece = piece;
        seam.sides[1].piece = piece + 1;
        seam.label = piece;
        seam.run = u32::try_from(k).unwrap();
        seams.seams.push(seam);
    }
    let edging = [Edging {
        kind: EdgingKind::Neckline,
        mm: 400.0,
        open: false,
        lap_mm: 0.0,
        laps: [None; 2],
    }];
    let print = |paper| {
        let pieces = parts.pieces();
        let mut sheet = Sheet::new();
        layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
        let meta = PrintMeta {
            lang: Lang::It,
            title: "Gonna a pannelli",
            size_label: "Taglia 44",
            body: &[],
            hem: true,
            centres: &[],
            openings: &[],
            entry: None,
            edging: &edging,
            zips: &Zips::NONE,
            slits: &Zips::NONE,
            bands: &Bands::NONE,
            facings: &Facings::NONE,
            pockets: &mou_io::pdf::Pockets::NONE,
            laps: &mou_io::pdf::Laps::NONE,
            flies: &mou_io::pdf::Flies::NONE,
            collars: &mou_io::pdf::Collars::NONE,
            flounces: &mou_io::pdf::Flounces::NONE,
        };
        let mut bytes = Vec::new();
        let pages = write_pdf(&pieces, &seams, &sheet, &meta, &mut bytes).expect("a pdf");
        assert_eq!(pages, page_count(&bytes));
        Printed { bytes, sheet }
    };
    let (long, large) = (print(Paper::A4Tiled), print(Paper::A0));
    let (pages, others) = (cover_pages(&long), cover_pages(&large));
    assert_eq!((pages.len(), others.len()), (4, 4));
    for (k, page) in streams(&long.bytes)[..pages.len()].iter().enumerate() {
        for (said, at) in texts_with_matrix(page) {
            assert!(at[5] > 11.0 * PT, "page {k}: {said} at {}", at[5]);
        }
        // No title is left alone at the bottom.
        let last = pages[k].last().expect("a text");
        assert!(
            !["Pezzi", "Tela", "Cuciture"].contains(&last.as_str()),
            "page {k}"
        );
    }
    let others = others.concat();
    let from = others
        .iter()
        .position(|t| t == "Pezzi")
        .expect("the pieces");
    let mut left = pages.iter().flatten();
    for line in &others[from..] {
        assert!(
            left.any(|t| t == line),
            "\"{line}\" is lost, or out of its place"
        );
    }
    for (k, name) in names.iter().enumerate() {
        let start = format!("{name}: tagliare");
        let listed = pages.iter().flatten().filter(|t| t.starts_with(&start));
        assert_eq!(listed.count(), 1, "piece {k}");
        let start = format!("{name} con ");
        let sewn = pages.iter().flatten().filter(|t| t.starts_with(&start));
        assert_eq!(sewn.count(), usize::from(k < 49), "seam {k}");
    }
    assert!(!pages.iter().flatten().any(|t| t.contains("... e")));
}

/// However many pieces there are, the cover says that the sewing is on the page after it only on
/// its first page, never on top of the page that has it.
#[test]
fn the_cover_points_ahead_from_its_first_page_only() {
    let mut pointed = 0;
    for count in 15..40 {
        let names: Vec<String> = (0..count).map(|k| format!("Pannello {k}")).collect();
        let boxes: Vec<_> = names.iter().map(|n| (n.as_str(), 30.0, 40.0)).collect();
        let pages = cover_pages(&print(&Parts::new(&boxes), Paper::A4Tiled, "Gonna"));
        let points = |page: &Vec<String>| page.iter().any(|t| t.contains("nella pagina dopo"));
        pointed += usize::from(points(&pages[0]));
        assert!(!pages[1..].iter().any(points), "{count}: {pages:?}");
        for name in &names {
            let start = format!("{name}: tagliare");
            assert!(
                pages.iter().flatten().any(|t| t.starts_with(&start)),
                "{count}: {name}"
            );
        }
    }
    assert!(pointed > 0);
}

/// The squares of 100 mm of a page, each as the corner above on the left, mm on the paper.
fn test_squares(page: &str, high_mm: f64) -> Vec<[f64; 2]> {
    let all = operands(page, "re").into_iter();
    let squares = all.filter(|r| {
        (r[2].abs() - 100.0 * PT).abs() < 0.01 && (r[3].abs() - 100.0 * PT).abs() < 0.01
    });
    squares
        .map(|r| {
            [
                r[0].min(r[0] + r[2]) / PT,
                high_mm - r[1].max(r[1] + r[3]) / PT,
            ]
        })
        .collect()
}

/// Boxes, which pages go to the copy shop, what is measured, and the sheet with the square.
type Case<'a> = (&'a [(&'a str, f64, f64)], &'a str, &'a str, Option<usize>);

/// On A0 the cover says that it is not for the copy shop, which pages are, and what to measure on
/// them: a square of 100 mm off every piece, on the first sheet with room, or the frame.
#[test]
fn the_cover_of_a0_sends_the_pattern_alone_to_the_copy_shop() {
    let cases: [Case; 4] = [
        (
            &[("Davanti", 300.0, 400.0)],
            "l'ultimo foglio di questo PDF",
            "misura il quadrato sul primo foglio A0: deve essere di 10 cm per lato",
            Some(0),
        ),
        (
            &[("Davanti", 700.0, 900.0), ("Dietro", 700.0, 900.0)],
            "gli ultimi 2 fogli di questo PDF",
            "misura il quadrato sul primo foglio A0: deve",
            Some(0),
        ),
        (
            &[("Davanti", 760.0, 1100.0), ("Dietro", 300.0, 400.0)],
            "gli ultimi 2 fogli di questo PDF",
            "misura il quadrato sul foglio A0 numero 2: deve",
            Some(1),
        ),
        (
            &[("Davanti", 760.0, 1100.0)],
            "l'ultimo foglio di questo PDF",
            "misura la cornice grigia del foglio A0: deve essere di 82,1 cm per 116,9 cm",
            None,
        ),
    ];
    for (boxes, last, measure, on) in cases {
        let parts = Parts::new(boxes);
        let printed = print(&parts, Paper::A0, "Gonna");
        let cover = cover_pages(&printed).concat().join(" ");
        assert!(cover.contains("Stampa al 100%"), "{cover}");
        assert!(cover.contains(last), "{cover}");
        assert!(cover.contains(measure), "{cover}");
        assert!(!cover.contains("Misura questo quadrato"), "{cover}");
        let all = streams(&printed.bytes);
        let sheets = &all[all.len() - printed.sheet.pages.len()..];
        for (n, (page, stream)) in printed.sheet.pages.iter().zip(sheets).enumerate() {
            let size = page.max - page.min;
            assert!((size.x - 821.0).abs() < 1e-9 && (size.y - 1169.0).abs() < 1e-9);
            let squares = test_squares(stream, 1189.0);
            assert_eq!(squares.len(), usize::from(on == Some(n)), "{n}: {measure}");
            for [x, y] in squares {
                let at = page.min + DVec2::new(x, y) - DVec2::splat(10.0);
                assert!(at.cmpge(page.min).all() && (at + 100.0).cmple(page.max).all());
                let pieces = parts.pieces();
                for (piece, origin) in pieces.iter().zip(&printed.sheet.at) {
                    let [lo, hi] = piece.cut_line.bbox.map(|p| p + *origin);
                    let clear = at.cmpgt(hi).any() || (at + 100.0).cmplt(lo).any();
                    assert!(clear, "{at:?} on {lo:?} {hi:?}");
                }
            }
        }
        let cover = cover_pages(&print(&parts, Paper::A4Tiled, "Gonna")).concat();
        let cover = cover.join(" ");
        assert!(!cover.contains("copisteria") && cover.contains("Misura questo quadrato"));
    }
}
