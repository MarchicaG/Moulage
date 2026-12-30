//! The cover in English (M9, T2) where a golden garment does not go: what the copy shop is told,
//! a print of several sizes, a seam that does not fit, and an order of sewing longer than a page.
//! The covers of the golden garments are in `crates/mou-core/tests/cover_en.rs`.

use glam::DVec2;
use mou_io::lang::Lang;
use mou_io::pdf::{
    Bands, Facings, Flies, Flounces, Laps, NestedSizes, Pockets, PrintMeta, Zips, write_nested_pdf,
    write_pdf,
};
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    Layer, Paper, PrintGather, PrintPiece, Sheet, SheetWorkspace, layout, layout_layers,
};

static NO_ZIPS: Zips = Zips::NONE;
static NO_BANDS: Bands = Bands::NONE;
static NO_FACINGS: Facings = Facings::NONE;
static NO_POCKETS: Pockets = Pockets::NONE;
static NO_LAPS: Laps = Laps::NONE;
static NO_FLIES: Flies = Flies::NONE;
static NO_FLOUNCES: Flounces = Flounces::NONE;
static NO_COLLARS: mou_io::pdf::Collars = mou_io::pdf::Collars::NONE;

/// A rectangle `w` by `h` mm with a margin of 10 mm.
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
    let piece = PatternPiece {
        points: ring(0.0),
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

/// The seams of `kinds`, each a step of its own between the two pieces: the length of its sides
/// and how many times longer the first is on purpose.
fn seams(kinds: &[(SeamKind, [f64; 2], f64)]) -> SeamTable {
    let mut table = SeamTable::default();
    for (&(kind, len_mm, fuller), k) in kinds.iter().zip(0..) {
        let side = |piece| SeamSide {
            piece,
            edge: 0,
            reversed: piece == 1,
            twin: false,
        };
        let other = u32::from(kind == SeamKind::Join);
        table.seams.push(Seam {
            arc: k,
            curve: k,
            kind,
            sides: [side(0), side(other)],
            label: k,
            len_mm,
            fullness: [fuller, 1.0],
            run: k,
        });
        table.runs.push(SeamRun {
            curve: k,
            seams: k..k + 1,
            len_mm,
            sewn_mm: [len_mm[0] / fuller, len_mm[1]],
        });
    }
    table
}

const fn meta(lang: Lang, size_label: &str) -> PrintMeta<'_> {
    PrintMeta {
        lang,
        title: "Skirt",
        size_label,
        body: &[],
        hem: true,
        centres: &[],
        openings: &[],
        entry: None,
        edging: &[],
        zips: &NO_ZIPS,
        slits: &NO_ZIPS,
        bands: &NO_BANDS,
        facings: &NO_FACINGS,
        pockets: &NO_POCKETS,
        laps: &NO_LAPS,
        flies: &NO_FLIES,
        collars: &NO_COLLARS,
        flounces: &NO_FLOUNCES,
    }
}

/// A free edge gathered from `from_mm`.
fn gathered(from_mm: f64) -> [Option<PrintGather>; 1] {
    [Some(PrintGather {
        from_mm,
        to_mm: 300.0,
        ease: false,
    })]
}

fn print_pieces<'a>(
    of: &'a [(PatternPiece, CutLine); 2],
    gather: &'a [Option<PrintGather>],
) -> [PrintPiece<'a>; 2] {
    let piece = |i: usize, name| PrintPiece {
        piece: &of[i].0,
        cut_line: &of[i].1,
        notches: &[],
        name,
        mirrored_pair: true,
        centre: &[],
        gather: if i == 0 { gather } else { &[] },
    };
    [piece(0, "Front"), piece(1, "Back")]
}

/// A string of the PDF as it is read, its octal bytes and its brackets without the backslash.
fn unescaped(raw: &str) -> String {
    let mut parts = raw.split('\\');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let octal = part.get(..3).and_then(|d| u8::from_str_radix(d, 8).ok());
        if let Some(byte) = octal {
            out.push(char::from(byte));
            out.push_str(&part[3..]);
        } else {
            out.push_str(part);
        }
    }
    out
}

/// The strings of every page with the height they are at, mm from the bottom of the paper: the
/// numbers of a text are written before it, its matrix last but for the string.
fn pages(bytes: &[u8]) -> Vec<Vec<(String, f64)>> {
    let all: String = bytes.iter().map(|&b| char::from(b)).collect();
    let streams = all.split("\nstream\n").skip(1);
    let streams = streams.map(|s| s.split("\nendstream").next().unwrap_or_default());
    let page = |stream: &str| {
        let mut out = Vec::new();
        let mut high = f64::NAN;
        for line in stream.lines() {
            if let Some((before, _)) = line.split_once(" Tm") {
                let last = before.split_whitespace().next_back();
                high = last.and_then(|n| n.parse().ok()).unwrap_or(f64::NAN) * 25.4 / 72.0;
            }
            if let (Some(from), Some(to)) = (line.find('('), line.rfind(") Tj")) {
                let said = unescaped(&line[from + 1..to]);
                out.push((said, high));
            }
        }
        out
    };
    streams.map(page).collect()
}

/// The pages of the cover: those before the first sheet.
fn cover_pages(bytes: &[u8]) -> Vec<Vec<(String, f64)>> {
    let mut all = pages(bytes);
    let is_sheet = |p: &Vec<(String, f64)>| {
        let label = |t: &str| t.contains("\u{B7} sheet ") || t.contains("\u{B7} foglio ");
        p.iter().any(|(t, _)| label(t))
    };
    all.truncate(all.iter().position(is_sheet).expect("a sheet"));
    all
}

/// The text of the cover, its lines joined again.
fn cover(bytes: &[u8]) -> String {
    let texts: Vec<String> = (cover_pages(bytes).into_iter().flatten())
        .map(|(t, _)| t)
        .collect();
    texts.join(" ")
}

fn print(
    of: &[(PatternPiece, CutLine); 2],
    table: &SeamTable,
    paper: Paper,
    lang: Lang,
) -> Vec<u8> {
    let gather = gathered(400.0);
    let pieces = print_pieces(of, &gather);
    let mut sheet = Sheet::new();
    layout(&pieces, paper, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let mut bytes = Vec::new();
    let meta = meta(lang, "Size IT 44");
    write_pdf(&pieces, table, &sheet, &meta, &mut bytes).expect("a pdf");
    bytes
}

fn assert_says(text: &str, all: &[&str]) {
    let mut rest = text;
    for said in all {
        let Some((_, after)) = rest.split_once(said) else {
            panic!("{said:?}, in this order, in {text}");
        };
        rest = after;
    }
}

#[test]
fn a_skirt_for_the_copy_shop() {
    let table = seams(&[
        (SeamKind::Dart, [100.0, 100.0], 1.0),
        (SeamKind::Join, [200.0, 200.2], 1.0),
        (SeamKind::Join, [200.0, 203.0], 1.0),
        (SeamKind::Join, [300.0, 200.0], 1.5),
    ]);
    let small = [rectangle(300.0, 500.0), rectangle(300.0, 500.0)];
    let one = cover(&print(&small, &table, Paper::A0, Lang::En));
    assert_says(
        &one,
        &[
            "Skirt",
            "Size IT 44 \u{B7} A0 for the copy shop \u{B7} 1 A0 sheet",
            "Print at 100% (actual size), not fitted to the page. Before you cut, measure the \
             square on the first A0 sheet: each side must be 10 cm long.",
            "10 cm (only for these A4 pages)",
            "How to print These instructions are on A4 pages: you can print them at home. Take the \
             pattern to the copy shop: it is the last sheet of this PDF. It must be printed on A0 \
             paper, at 100%.",
            "Pattern pieces Front: cut 1 pair (2 mirrored) Back: cut 1 pair (2 mirrored) Front, free edge drawn as a wavy line: gather \
             from 400.0 to 300.0 mm. Spread the extra fabric evenly.",
            "Fabric You need ",
            "Seams Before you lift the paper off the fabric, ",
            " the dart lines, circles and crosses on the wrong side with tailor's chalk. How every \
             seam is sewn, unless a step says otherwise. Lay the two edges one on \
             the other, right sides together",
            "Sew together the edges with the same letter, notch to notch, in this order: 1. Sew dart \
             A. Do not cut a dart open: ",
            " 2. Sew B to B. 3. Sew C to C. 4. Sew D to D, gathering the longer side. Do not press \
             this seam open: zigzag the two seam allowances together. 5. Sew the hem. Fold the edge \
             to the wrong side along the dashed line, ",
            "Wavy edge: it is longer than the edge it is sewn to, on purpose.",
            "Front, dart: 100.0 and 100.0 mm",
            "Front with Back: 200.0 and 200.2 mm",
            "Front with Back: 200.0 and 203.0 mm, difference 3.0 mm (more than ",
            "Front with Back: gather from 300.0 to 200.0 mm",
        ],
    );
    let large = [rectangle(700.0, 900.0), rectangle(700.0, 900.0)];
    let two = cover(&print(&large, &table, Paper::A0, Lang::En));
    assert_says(
        &two,
        &[
            "2 A0 sheets",
            "it is the last 2 sheets of this PDF. It must be printed on A0 paper, at 100%.",
        ],
    );
}

#[test]
fn three_sizes_in_one_print() {
    let sizes = [54, 46, 38];
    let of = [360.0, 330.0, 300.0].map(|w| [rectangle(w, 500.0), rectangle(w, 500.0)]);
    let gather = [500.0, 450.0, 400.0].map(gathered);
    let pieces: Vec<_> = of
        .iter()
        .zip(&gather)
        .map(|(of, gather)| print_pieces(of, gather))
        .collect();
    let layers: Vec<Layer<'_>> = pieces
        .iter()
        .map(|pieces| Layer {
            pieces,
            shift: &[DVec2::ZERO; 2],
        })
        .collect();
    let mut sheet = Sheet::new();
    layout_layers(&layers, Paper::A0, &mut SheetWorkspace::new(), &mut sheet).expect("a layout");
    let table = seams(&[(SeamKind::Join, [200.0, 200.0], 1.0)]);
    let nested = NestedSizes {
        sizes: &sizes,
        // The largest has a waistband there.
        hems: &[false, true, true],
        openings: &[&[], &[], &[]],
        zips: &[&NO_ZIPS; 3],
        slits: &[&NO_ZIPS; 3],
        entries: &[None; 3],
        edging: &[&[], &[], &[]],
        bands: &[&NO_BANDS; 3],
        facings: &[&NO_FACINGS; 3],
        pockets: &[&NO_POCKETS; 3],
        laps: &[&NO_LAPS; 3],
        flies: &[&NO_FLIES; 3],
        collars: &[&NO_COLLARS; 3],
        flounces: &[&NO_FLOUNCES; 3],
    };
    let mut bytes = Vec::new();
    let meta = meta(Lang::En, "Sizes IT 38-46-54");
    write_nested_pdf(&layers, &nested, &table, &sheet, &meta, &mut bytes).expect("a pdf");
    let said = cover(&bytes);
    assert_says(
        &said,
        &[
            "Sizes Cut along the line of your size. Each size has its own kind of line, with its \
             number written along it, and its own darts and notches. The seam line, the letters, \
             the grainline and the name are drawn only once, on size IT 54. For the other sizes, \
             sew at the same distance from the edge. Size IT 54 Size IT 46 Size IT 38",
            "Fabric You need fabric 140 cm wide: ",
            " for size IT 38; ",
            " for sizes IT 46 and 54. This includes an allowance for shrinkage. Fold it in half lengthwise \
             and lay the pieces on it with the grainline along the length of the fabric.",
            "Seams (lengths for size IT 54) Before you lift the paper off the fabric, ",
            "How every seam is sewn, unless a step says otherwise. ",
            "Sew together the edges with the same letter, notch to notch, in this order: 1. Sew A to \
             A. 2. Sizes IT 38 and 46: sew the hem. ",
        ],
    );
    assert_says(
        &said,
        &[
            "Front, free edge drawn as a wavy line: size IT 54, gather from 500.0 to 300.0 mm; size \
             IT 46, gather from 450.0 to 300.0 mm; size IT 38, gather from 400.0 to 300.0 mm. Spread \
             the extra fabric evenly.",
        ],
    );
}

/// More seams than two pages hold: every step and every line is there, once, over the bottom of
/// the page, and the first page says where they are.
#[test]
fn a_long_order_of_sewing_loses_no_step() {
    let of = [rectangle(300.0, 500.0), rectangle(300.0, 500.0)];
    let table = seams(&[(SeamKind::Join, [300.0, 200.0], 1.5); 170]);
    for (lang, sew, last, ahead) in [
        (
            Lang::En,
            "gathering the longer side.",
            "171. Sew the hem.",
            "The order of sewing is on the next page.",
        ),
        (
            Lang::It,
            "arricciando il lato pi\u{F9} lungo.",
            "171. Fai l'orlo.",
            "L'ordine in cui cucire \u{E8} nella pagina dopo questa.",
        ),
    ] {
        let bytes = print(&of, &table, Paper::A4Tiled, lang);
        let said = cover(&bytes);
        assert_eq!(said.matches(sew).count(), 170, "{said}");
        assert_eq!(said.matches(last).count(), 1);
        assert_eq!(said.matches(ahead).count(), 1);
        let list = match lang {
            Lang::En => "Front with Back: gather from 300.0 to 200.0 mm",
            Lang::It => "Davanti con Dietro: arricciare da 300,0 a 200,0 mm",
        };
        assert_eq!(said.matches(list).count(), 170, "{said}");
        for (text, high) in cover_pages(&bytes).iter().flatten() {
            assert!(*high > 8.0, "{text} at {high}");
        }
    }
}
