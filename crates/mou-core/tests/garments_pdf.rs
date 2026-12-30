//! Seven garments that are not the golden ones, from the edits of the engine to the PDF
//! (M3-T07; review of M2, cases 2, 4 and 5 and the minor n4): four gores, a princess bodice, a
//! V at the waist, a V on the hem, the wide V of N2, a tube skirt, a bodice over gores, at
//! the sizes 38, 44 and 54, with the margins of their documents and with a lengthened hem,
//! on A4 tiles and on A0.
//!
//! What is checked is read **from the file** (`common/pdf_read.rs`), not from the engine:
//!
//! - the pages: one per sheet of the preview and the cover, and the test square of 100 mm;
//! - the seams of the cover: the two sides of each as long as each other within 0.5 mm, or the
//!   difference written and the seam among the `seamOff` warnings of `exportReady`: never a
//!   difference without a warning (a block is a refusal of the export, seen as one);
//! - the length of every edge as printed against its `lenMm` of the protocol, within 0.05 mm,
//!   on the pieces drawn whole on one sheet;
//! - the pieces recomposed from the tiles: every point of the cutting line and of the seam
//!   line is on every sheet that holds it, at its place within 0.01 mm.
//!
//! - a gathered edge (M3 stage C, review m5): the wave of the file is read back, see
//!   [`a_gathered_waist_is_read_from_the_file`].
//!
//! Where a garment is not printable, the test says why and pins it.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

#[allow(clippy::duplicate_mod)]
#[path = "common/mirrored.rs"]
mod mirrored;

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::fmt::Write as _;

use garments::{Kind, SIZES};
use glam::DVec2;
use mou_core::{
    Command, Engine, Event, PagesView, Paper, PatternView, PrintWarning, RejectReason, UiUpdate,
};
use mou_pattern::sheet::{Paper as SheetPaper, Turn};
use pdf_read::Pdf;

/// A printed edge against its `lenMm`, mm.
const EDGE_MM: f64 = 0.05;
/// A point of a piece against the one drawn, mm.
const POINT_MM: f64 = 0.01;
/// The two sides of a seam, mm (`SEAM_TOL_MM`); the cover writes one decimal, so what it
/// says may be 0.1 off.
const SEAM_MM: f64 = 0.5;
const COVER_ROUNDING_MM: f64 = 0.1;

/// A full update after one more frame.
fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

fn update(engine: &mut Engine) -> Option<UiUpdate> {
    let json = engine.write_update_json()?.to_owned();
    Some(serde_json::from_str(&json).expect("an update"))
}

/// The table and the preview of the print on `paper`, with the geometry buffer.
fn preview(engine: &mut Engine, paper: Paper) -> (PatternView, PagesView, Vec<f32>) {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    garments::settle(engine);
    let table = full(engine).pattern.expect("the table");
    let pages = table.pages.clone().expect("the preview");
    (table, pages, engine.pattern_geometry().to_vec())
}

/// Exports on `paper`: the event of the frame and the bytes taken.
fn export(engine: &mut Engine, paper: Paper) -> (Event, Vec<u8>) {
    let _ = update(engine);
    lang::italian(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: Some("Prova".into()),
        sizes: Box::default(),
    });
    engine.process();
    let events = update(engine).expect("an update with the event").events;
    let event = events
        .into_iter()
        .find(|e| matches!(e, Event::ExportReady { .. } | Event::CommandRejected { .. }))
        .expect("the outcome of the export");
    (event, engine.take_export())
}

const fn sheet_paper(paper: Paper) -> SheetPaper {
    match paper {
        Paper::A4 => SheetPaper::A4Tiled,
        Paper::A0 => SheetPaper::A0,
    }
}

/// What a check found, for the summary.
#[derive(Default, Debug)]
struct Stats {
    prints: usize,
    blocked: Vec<String>,
    edges: usize,
    edge_worst_mm: f64,
    seams: usize,
    seam_worst_mm: f64,
    seams_off: usize,
    points: usize,
    whole_pieces: usize,
    split_pieces: usize,
}

/// The letters of a seam as the cover writes them.
fn letter(label: u32) -> String {
    let mut n = label;
    let mut out = Vec::new();
    loop {
        out.push(char::from(b'A' + u8::try_from(n % 26).expect("a letter")));
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.iter().rev().collect()
}

fn number(token: &str) -> Option<f64> {
    token.replace(',', ".").parse().ok()
}

/// What the cover says of a seam: the two lengths and, if written, the difference.
#[derive(Debug, PartialEq)]
struct CoverSeam {
    lengths: [f64; 2],
    said_diff: Option<f64>,
}

/// How many pages the cover has: those before the first sheet.
fn cover_pages(pdf: &Pdf) -> usize {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    first.expect("a sheet")
}

/// The seams in the legend of the cover, by letter, and the number of those it left out.
fn cover_seams(pdf: &Pdf) -> (Vec<(String, CoverSeam)>, usize) {
    let cover = pdf.pages[..cover_pages(pdf)].iter();
    let texts: Vec<&String> = cover.flat_map(|p| &p.texts).collect();
    let mut out = Vec::new();
    let mut left_out = 0;
    for (k, text) in texts.iter().enumerate() {
        if *text == "... e un'altra cucitura" {
            left_out = 1;
        }
        if let Some(rest) = text.strip_prefix("... e altre ") {
            left_out = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .expect("a count");
        }
        let Some((_, tail)) = text.rsplit_once(": ") else {
            continue;
        };
        let t: Vec<&str> = tail.split_whitespace().collect();
        if t.len() < 4 || t[1] != "e" || !t[3].starts_with("mm") {
            continue;
        }
        let (Some(a), Some(b)) = (number(t[0]), number(t[2])) else {
            continue;
        };
        let said_diff = (t.len() > 5 && t[4] == "differenza")
            .then(|| number(t[5]))
            .flatten();
        let letter = texts.get(k + 1).expect("the letter after the line");
        let letter = (*letter).clone();
        out.push((
            letter,
            CoverSeam {
                lengths: [a, b],
                said_diff,
            },
        ));
    }
    (out, left_out)
}

/// The points of a span of the geometry buffer, mm.
fn points(geometry: &[f32], span: mou_core::Span) -> Vec<DVec2> {
    (span.offset..span.offset + span.count)
        .map(|i| {
            let i = 2 * i as usize;
            DVec2::new(f64::from(geometry[i]), f64::from(geometry[i + 1]))
        })
        .collect()
}

/// Where a path of page `n` is in the plane of the sheets.
fn in_sheets(p: DVec2, page_min: [f32; 2], paper: SheetPaper) -> DVec2 {
    p - DVec2::splat(paper.border_mm()) + DVec2::new(f64::from(page_min[0]), f64::from(page_min[1]))
}

fn problem(list: &mut Vec<String>, what: &str, text: &str) {
    list.push(format!("{what}: {text}"));
}

/// Checks one print: the file against the engine. Returns what it found; every mismatch is
/// in `problems`.
#[allow(clippy::too_many_lines)]
fn check_print(
    what: &str,
    engine: &mut Engine,
    paper: Paper,
    size: u32,
    stats: &mut Stats,
    problems: &mut Vec<String>,
) {
    let (table, pages, geometry) = preview(engine, paper);
    let (event, bytes) = export(engine, paper);
    stats.prints += 1;
    if let Some(why) = pages.blocked {
        // Not printable: the preview says why, the export is refused for the same reason.
        stats.blocked.push(format!("{what}: {why:?}"));
        match event {
            Event::CommandRejected {
                reason: RejectReason::NotPrintable,
                print: Some(again),
                ..
            } if again == why => {}
            other => problem(
                problems,
                what,
                &format!("blocked by {why:?}, export {other:?}"),
            ),
        }
        if !bytes.is_empty() {
            problem(problems, what, "a refused export left bytes");
        }
        return;
    }
    let Event::ExportReady {
        bytes: count,
        pages: page_count,
        size: body_size,
        warnings,
        ..
    } = event
    else {
        problem(problems, what, &format!("not blocked, export {event:?}"));
        return;
    };
    if warnings != pages.warnings || body_size != Some(size) || count as usize != bytes.len() {
        problem(
            problems,
            what,
            "the event does not say what the preview says",
        );
    }
    let pdf = pdf_read::read(&bytes);
    let sheet_paper = sheet_paper(paper);

    // Pages: the cover, in two if the seams do not fit on the first, and one per sheet; the test
    // square.
    let covers = cover_pages(&pdf);
    if pdf.pages.len() != pages.sheets.len() + covers
        || pdf.page_objects != pdf.pages.len()
        || page_count as usize != pdf.pages.len()
    {
        problem(
            problems,
            what,
            &format!(
                "{} streams, {} page objects, {page_count} said, {} sheets",
                pdf.pages.len(),
                pdf.page_objects,
                pages.sheets.len()
            ),
        );
        return;
    }
    let square = pdf.pages[0].paths.iter().any(|p| {
        let edge = |a: usize, b: usize| p.pts[a].distance(p.pts[b]);
        p.rect
            && (p.width_mm - pdf_read::CUT_MM).abs() < 1e-3
            && (edge(0, 1) - 100.0).abs() < 0.01
            && (edge(1, 2) - 100.0).abs() < 0.01
    });
    if !square {
        problem(problems, what, "no test square of 100 mm on the cover");
    }

    // The seams of the cover.
    let (cover, left_out) = cover_seams(&pdf);
    if cover.len() + left_out != table.seams.len() {
        problem(
            problems,
            what,
            &format!(
                "{} seams on the cover and {left_out} left out, {} on the table",
                cover.len(),
                table.seams.len()
            ),
        );
    }
    for seam in &table.seams {
        let piece_edge = |side: mou_core::SeamSideView| {
            table
                .pieces
                .iter()
                .find(|p| p.id == side.piece)
                .and_then(|p| p.edges.get(side.edge as usize))
                .map(|e| e.len_mm)
        };
        let name = letter(seam.label);
        let Some((_, said)) = cover.iter().find(|(l, _)| *l == name) else {
            if left_out == 0 {
                problem(problems, what, &format!("seam {name} not on the cover"));
            }
            continue;
        };
        stats.seams += 1;
        // The two lengths of the cover are those of the table.
        for (side, len) in seam.sides.iter().zip(said.lengths) {
            match piece_edge(*side) {
                Some(mm) if (mm - len).abs() <= COVER_ROUNDING_MM / 2.0 + 1e-9 => {}
                other => problem(
                    problems,
                    what,
                    &format!("seam {name}: the cover says {len}, the table {other:?}"),
                ),
            }
        }
        let diff = said.lengths[1] - said.lengths[0];
        stats.seam_worst_mm = stats.seam_worst_mm.max(diff.abs());
        let warned = warnings
            .iter()
            .any(|w| matches!(*w, PrintWarning::SeamOff { label, .. } if label == seam.label));
        if diff.abs() > SEAM_MM + COVER_ROUNDING_MM && !(said.said_diff.is_some() && warned) {
            problem(
                problems,
                what,
                &format!(
                    "seam {name}: sides {:?} differ by {diff:.2} mm, written {:?}, warned {warned}",
                    said.lengths, said.said_diff
                ),
            );
        }
        if said.said_diff.is_some() {
            stats.seams_off += 1;
            if !warned || seam.diff_mm.is_none() {
                problem(
                    problems,
                    what,
                    &format!("seam {name}: a difference on the cover without a warning"),
                );
            }
        } else if warned {
            problem(
                problems,
                what,
                &format!("seam {name}: warned, not written on the cover"),
            );
        }
    }

    // The pieces on the sheets, from the page streams.
    for placed in &pages.pieces {
        let Some(piece) = table.pieces.iter().find(|p| p.id == placed.id) else {
            problem(
                problems,
                what,
                &format!("{:?} placed, not on the table", placed.id),
            );
            continue;
        };
        let turn = if placed.turned {
            Turn::Quarter
        } else {
            Turn::None
        };
        let at = DVec2::new(f64::from(placed.at_mm[0]), f64::from(placed.at_mm[1]));
        let to_sheets = |p: DVec2| turn.apply(p) + at;
        let outline: Vec<DVec2> = points(&geometry, piece.outline)
            .into_iter()
            .map(to_sheets)
            .collect();
        let cut: Vec<DVec2> = points(&geometry, piece.cut_line)
            .into_iter()
            .map(to_sheets)
            .collect();

        // Every point of the cutting and the seam line is on every sheet that holds it.
        for (kind, line) in [("cutting", &cut), ("seam", &outline)] {
            for (j, &q) in line.iter().enumerate() {
                let mut holders = 0;
                for (n, sheet) in pages.sheets.iter().enumerate() {
                    let (min, max) = (
                        DVec2::new(f64::from(sheet.min_mm[0]), f64::from(sheet.min_mm[1])),
                        DVec2::new(f64::from(sheet.max_mm[0]), f64::from(sheet.max_mm[1])),
                    );
                    if q.cmplt(min - 1e-4).any() || q.cmpgt(max + 1e-4).any() {
                        continue;
                    }
                    holders += 1;
                    let inside = q.cmpge(min + 0.05).all() && q.cmple(max - 0.05).all();
                    let drawn = pdf.pages[n + covers].paths.iter().any(|path| {
                        let wanted = if kind == "cutting" {
                            path.is_cut()
                        } else {
                            path.dashed && path.gray == 0.0
                        };
                        wanted
                            && path.pts.iter().any(|&p| {
                                in_sheets(p, sheet.min_mm, sheet_paper).distance(q) < POINT_MM
                            })
                    });
                    if inside && !drawn {
                        problem(
                            problems,
                            what,
                            &format!("{:?} {kind} point {j} {q:?} not on sheet {n}", placed.id),
                        );
                    }
                    stats.points += 1;
                }
                if holders == 0 {
                    problem(
                        problems,
                        what,
                        &format!("{:?} {kind} point {j} {q:?} on no sheet", placed.id),
                    );
                }
            }
        }

        // The seam line drawn whole on a sheet: the length of each edge as printed.
        let first = outline[0];
        let ring = pages.sheets.iter().enumerate().find_map(|(n, sheet)| {
            pdf.pages[n + covers].paths.iter().find_map(|path| {
                let q: Vec<DVec2> = path
                    .pts
                    .iter()
                    .map(|&p| in_sheets(p, sheet.min_mm, sheet_paper))
                    .collect();
                (path.is_seam() && q.len() == outline.len() && q[0].distance(first) < POINT_MM)
                    .then_some(q)
            })
        });
        let Some(ring) = ring else {
            stats.split_pieces += 1;
            continue;
        };
        stats.whole_pieces += 1;
        for (k, edge) in piece.edges.iter().enumerate() {
            let from = (edge.span.offset - piece.outline.offset) as usize;
            let to = from + edge.span.count as usize - 1;
            let printed: f64 = ring[from..=to]
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum();
            let off = (printed - edge.len_mm).abs();
            stats.edges += 1;
            stats.edge_worst_mm = stats.edge_worst_mm.max(off);
            if off > EDGE_MM {
                problem(
                    problems,
                    what,
                    &format!(
                        "{:?} edge {k} (line {}): printed {printed:.3} mm, lenMm {:.3}",
                        placed.id, edge.curve.0, edge.len_mm
                    ),
                );
            }
        }
    }
}

/// The garments and variants whose print is blocked, and why: what the test pins.
///
/// - The tube skirt with its hem lengthened by 350 mm on A0: no sheet holds the piece either way
///   it is turned (`tooLarge`); A4 tiles it.
fn expected_block(kind: Kind, longer: bool, paper: Paper) -> Option<&'static str> {
    match (kind, longer, paper) {
        (Kind::Tube, true, Paper::A0) => Some("TooLarge"),
        _ => None,
    }
}

#[test]
fn the_garments_print_what_the_engine_says() {
    let mut stats = Stats::default();
    let mut problems = Vec::new();
    for kind in Kind::ALL {
        for size in SIZES {
            for longer in [false, true] {
                let mut engine = garments::engine(kind, size, longer);
                for paper in [Paper::A4, Paper::A0] {
                    let what = format!(
                        "{} {size} {paper:?}{}",
                        kind.name(),
                        if longer { " longer" } else { "" }
                    );
                    let before = stats.blocked.len();
                    check_print(&what, &mut engine, paper, size, &mut stats, &mut problems);
                    // Blocked where the test says so, and only there.
                    let blocked = stats.blocked.len() > before;
                    let why = stats.blocked.last().map_or("", String::as_str);
                    match (blocked, expected_block(kind, longer, paper)) {
                        (true, Some(key)) if why.contains(key) => {}
                        (false, None) => {}
                        (true, expected) => {
                            problem(
                                &mut problems,
                                &what,
                                &format!("blocked ({why}), expected {expected:?}"),
                            );
                        }
                        (false, Some(key)) => {
                            problem(&mut problems, &what, &format!("printed, expected {key}"));
                        }
                    }
                }
            }
        }
    }
    let mut summary = String::new();
    let _ = write!(
        summary,
        "{} prints, {} blocked, {} seams (worst {:.2} mm apart, {} written off), {} edges \
         (worst {:.4} mm off lenMm) on {} whole pieces and {} split ones, {} points",
        stats.prints,
        stats.blocked.len(),
        stats.seams,
        stats.seam_worst_mm,
        stats.seams_off,
        stats.edges,
        stats.edge_worst_mm,
        stats.whole_pieces,
        stats.split_pieces,
        stats.points
    );
    println!("{summary}");
    for line in &stats.blocked {
        println!("blocked: {line}");
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// A hem lengthened on the line of a V at the waist: the narrow V of the test, 60 mm wide at the mouth
/// and about 200 mm long, takes 60 mm and takes 160, as the V on the hem of `v_bodice.json` does. (Its
/// sides met below 60 mm until a hem was cut to go round the body it covers, `hem_cover.rs`.)
#[test]
fn a_hem_on_a_v_at_the_waist_is_taken() {
    for (kind, mm) in [
        (Kind::VWaist, 60.0),
        (Kind::VWaist, 160.0),
        (Kind::VHem, 160.0),
    ] {
        let (mut engine, hem) = garments::built(kind);
        let edit = mou_core::Edit::SetCurveDrop { curve: hem, mm };
        let label = mou_core::EditLabel::SetHemDrop;
        engine.apply_line_edit(edit, None, label).expect("a drop");
        engine.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        let (_, pages, _) = preview(&mut engine, Paper::A4);
        assert_eq!(pages.blocked, None, "{kind:?} {mm} mm");
    }
}

// ---------------------------------------------------------------------------------------------
// Native against wasm32 (M3-T07, review of M2 case 5): `scripts/wasm-parity.mjs` runs these
// two with the module in node in between.

/// Where the documents and the files of the comparison are.
fn parity_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/wasm-parity")
}

/// What a print gave: the PDF (empty if blocked), the full update and the geometry buffer.
struct Printed {
    pdf: Vec<u8>,
    update: String,
    geometry: Vec<f32>,
}

/// `json` at `size` printed on `paper`: a new engine opens the document, takes the size,
/// settles in the pattern mode, says the table in full and exports. The same steps, in the
/// same order, as `print` in `scripts/wasm-parity/lib.rs` (the module that runs under node).
fn print_document(json: &str, size: u32, paper: Paper) -> Printed {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: mou_core::GestureId(50),
    });
    engine.process();
    while engine.curves_pending() > 0 {
        engine.update_graph();
    }
    engine.submit(Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    garments::settle(&mut engine);
    engine.mark_all_dirty();
    engine.process();
    let update = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let geometry = engine.pattern_geometry().to_vec();
    engine.submit(Command::ExportPdf {
        paper,
        title: Some("Prova".into()),
        sizes: Box::default(),
    });
    engine.process();
    Printed {
        pdf: engine.take_export(),
        update,
        geometry,
    }
}

/// The name of a case of the comparison: the same words in the files and in the script.
fn parity_name(kind: usize, longer: bool, size: u32, paper: Paper) -> String {
    let paper = if paper == Paper::A4 { "a4" } else { "a0" };
    format!(
        "g{kind}-{}-{size}-{paper}",
        if longer { "long" } else { "base" }
    )
}

/// The cases of the comparison opened by a fan (D59-C): the skirt of `tests/golden/`, its hem
/// lengthened by its 400 mm and opened to a fan of 90° (the ratio of each piece derived at
/// each size), at the three sizes on A4: the bytes of the opened outline on both targets.
///
/// And the circle skirt of `tests/golden/gonna-ruota/` (half a circle, D59) and the bodice
/// with a puffed sleeve of `tests/golden/corpetto-manica/` (M3-T35: an ease, two openings on
/// one piece, a gathered hem) and the dress of `tests/golden/abito/` (M3-T41: the half circle
/// below a bodice with darts) at the three sizes on A4 and A0: their documents as they are.
fn fan_parity_cases() -> impl Iterator<Item = (String, u32, Paper)> {
    let skirt = SIZES
        .into_iter()
        .map(|size| (format!("f0-fan-{size}-a4"), size, Paper::A4));
    let golden = ["f1-ruota", "f2-manica", "f3-abito"]
        .into_iter()
        .flat_map(|garment| {
            SIZES.into_iter().flat_map(move |size| {
                [(Paper::A4, "a4"), (Paper::A0, "a0")]
                    .into_iter()
                    .map(move |(paper, name)| (format!("{garment}-{size}-{name}"), size, paper))
            })
        });
    skirt.chain(golden)
}

/// The document of a case of [`fan_parity_cases`].
fn fan_parity_json(name: &str) -> String {
    let golden = |dir: &str| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(dir)
            .join("project.json");
        std::fs::read_to_string(path).expect("a golden garment")
    };
    if name.starts_with("f1-") {
        golden("gonna-ruota")
    } else if name.starts_with("f2-") {
        golden("corpetto-manica")
    } else if name.starts_with("f3-") {
        golden("abito")
    } else {
        fan_parity_document()
    }
}

/// The document of [`fan_parity_cases`].
fn fan_parity_document() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna/project.json");
    let text = std::fs::read_to_string(path).expect("the golden skirt");
    let mut doc: serde_json::Value = serde_json::from_str(&text).expect("a document");
    let hem = doc["edges"]["drops"][0]["curve"].clone();
    doc["edges"]["fans"] = serde_json::json!([{ "curve": hem, "deg": 90.0 }]);
    let json = doc.to_string();
    // Guard: a document the engine opens, with the fan.
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json: json.clone() });
    engine.process();
    assert_eq!(engine.document().edges.fans().count(), 1, "the fan");
    json
}

fn parity_cases() -> impl Iterator<Item = (usize, bool, u32, Paper)> {
    (0..Kind::ALL.len()).flat_map(|k| {
        [false, true].into_iter().flat_map(move |longer| {
            SIZES.into_iter().flat_map(move |size| {
                [Paper::A4, Paper::A0]
                    .into_iter()
                    .map(move |paper| (k, longer, size, paper))
            })
        })
    })
}

#[test]
#[ignore = "step one of scripts/wasm-parity.mjs: writes the documents and the native files"]
fn wasm_parity_write_the_native_side() {
    let dir = parity_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    let mut documents = std::collections::HashMap::new();
    for (k, longer, size, paper) in parity_cases() {
        let json = documents
            .entry((k, longer))
            .or_insert_with(|| garments::document_json(Kind::ALL[k], longer));
        write_native_side(
            &dir,
            &parity_name(k, longer, size, paper),
            json,
            size,
            paper,
        );
    }
    for (name, size, paper) in fan_parity_cases() {
        write_native_side(&dir, &name, &fan_parity_json(&name), size, paper);
    }
}

/// Writes into `dir` the document and the native files of the case `name`.
fn write_native_side(dir: &std::path::Path, name: &str, json: &str, size: u32, paper: Paper) {
    let printed = print_document(json, size, paper);
    let write = |ext: &str, bytes: &[u8]| {
        std::fs::write(dir.join(format!("{name}.{ext}")), bytes).expect("write");
    };
    write("doc.json", json.as_bytes());
    write("native.pdf", &printed.pdf);
    write("native.update.json", printed.update.as_bytes());
    let floats: Vec<u8> = printed
        .geometry
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    write("native.geometry", &floats);
}

/// The distance from `p` to the polyline `line`.
fn distance_to(p: DVec2, line: &[DVec2]) -> f64 {
    line.windows(2)
        .map(|w| {
            let along = w[1] - w[0];
            let t = ((p - w[0]).dot(along) / along.length_squared().max(f64::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            p.distance(w[0] + along * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The Hausdorff distance between two polylines, whatever their points: the largest distance
/// from a point of one to the other.
fn hausdorff(a: &[DVec2], b: &[DVec2]) -> f64 {
    let one_way =
        |from: &[DVec2], to: &[DVec2]| from.iter().map(|&p| distance_to(p, to)).fold(0.0, f64::max);
    one_way(a, b).max(one_way(b, a))
}

/// `line` as `n` points at equal steps of arc length.
fn resampled(line: &[DVec2], n: usize) -> Vec<DVec2> {
    let total: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = Vec::with_capacity(n);
    let (mut seg, mut before) = (0, 0.0);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let target = total * k as f64 / (n - 1) as f64;
        while seg + 2 < line.len() && before + line[seg].distance(line[seg + 1]) < target {
            before += line[seg].distance(line[seg + 1]);
            seg += 1;
        }
        let len = line[seg].distance(line[seg + 1]).max(f64::MIN_POSITIVE);
        let t = ((target - before) / len).clamp(0.0, 1.0);
        out.push(line[seg].lerp(line[seg + 1], t));
    }
    out
}

/// `b` moved by the rigid motion (a turn and a shift) that brings it nearest to `a`, in the
/// least squares of the points taken at equal steps of arc length.
fn aligned(a: &[DVec2], b: &[DVec2]) -> Vec<DVec2> {
    const N: usize = 400;
    let (ra, rb) = (resampled(a, N), resampled(b, N));
    #[allow(clippy::cast_precision_loss)]
    let centre = |l: &[DVec2]| l.iter().sum::<DVec2>() / l.len() as f64;
    let (ca, cb) = (centre(&ra), centre(&rb));
    let (mut sin, mut cos) = (0.0, 0.0);
    for (p, q) in rb.iter().zip(&ra) {
        let (p, q) = (*p - cb, *q - ca);
        sin += p.x * q.y - p.y * q.x;
        cos += p.x * q.x + p.y * q.y;
    }
    let angle = sin.atan2(cos);
    let rot = DVec2::from_angle(angle);
    b.iter().map(|&p| rot.rotate(p - cb) + ca).collect()
}

/// How two prints of the same case differ, in mm.
#[derive(Debug, Default, Clone, Copy)]
struct Difference {
    /// The largest difference between the lengths of an edge.
    edge: f64,
    /// The largest difference between the difference of the two sides of a seam.
    seam: f64,
    /// The largest Hausdorff distance between an outline or a cutting line in the frame of its
    /// piece, whatever the points.
    shape: f64,
    /// The same after the best turn and shift of one onto the other: what is left of the shape.
    rigid: f64,
    /// The largest difference between two lengths written on the cover (one decimal).
    cover: f64,
    /// Pieces whose outline has not the same number of points.
    other_points: usize,
    same_pdf: bool,
}

impl Difference {
    fn worst(self, other: Self) -> Self {
        Self {
            edge: self.edge.max(other.edge),
            seam: self.seam.max(other.seam),
            shape: self.shape.max(other.shape),
            rigid: self.rigid.max(other.rigid),
            cover: self.cover.max(other.cover),
            other_points: self.other_points + other.other_points,
            same_pdf: self.same_pdf && other.same_pdf,
        }
    }
}

fn load_side(dir: &std::path::Path, name: &str, side: &str) -> (Vec<u8>, UiUpdate, Vec<f32>) {
    let read = |ext: &str| {
        std::fs::read(dir.join(format!("{name}.{side}.{ext}")))
            .unwrap_or_else(|e| panic!("{name}.{side}.{ext}: {e} (run scripts/wasm-parity.mjs)"))
    };
    let update = serde_json::from_slice(&read("update.json")).expect("an update");
    let geometry = read("geometry")
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    (read("pdf"), update, geometry)
}

fn difference(
    (pdf_a, up_a, geo_a): &(Vec<u8>, UiUpdate, Vec<f32>),
    (pdf_b, up_b, geo_b): &(Vec<u8>, UiUpdate, Vec<f32>),
) -> Result<Difference, String> {
    let mut out = Difference {
        same_pdf: pdf_a == pdf_b,
        ..Difference::default()
    };
    let (ta, tb) = (
        up_a.pattern.as_ref().expect("a table"),
        up_b.pattern.as_ref().expect("a table"),
    );
    if ta.pieces.len() != tb.pieces.len() || ta.seams.len() != tb.seams.len() {
        return Err("another number of pieces or seams".to_owned());
    }
    let edge_len = |t: &PatternView, piece: mou_core::PieceId, edge: u32| {
        t.pieces
            .iter()
            .find(|p| p.id == piece)
            .and_then(|p| p.edges.get(edge as usize))
            .map(|e| e.len_mm)
    };
    for (pa, pb) in ta.pieces.iter().zip(&tb.pieces) {
        if pa.id != pb.id || pa.edges.len() != pb.edges.len() {
            return Err(format!("{:?}: another number of edges", pa.id));
        }
        for (ea, eb) in pa.edges.iter().zip(&pb.edges) {
            out.edge = out.edge.max((ea.len_mm - eb.len_mm).abs());
        }
        out.other_points += usize::from(pa.outline.count != pb.outline.count);
        for (sa, sb) in [(pa.outline, pb.outline), (pa.cut_line, pb.cut_line)] {
            let (la, lb) = (points(geo_a, sa), points(geo_b, sb));
            if !la.is_empty() && !lb.is_empty() {
                out.shape = out.shape.max(hausdorff(&la, &lb));
                out.rigid = out.rigid.max(hausdorff(&la, &aligned(&la, &lb)));
            }
        }
    }
    for (sa, sb) in ta.seams.iter().zip(&tb.seams) {
        let diff = |t: &PatternView, s: &mou_core::SeamView| {
            edge_len(t, s.sides[1].piece, s.sides[1].edge)
                .zip(edge_len(t, s.sides[0].piece, s.sides[0].edge))
                .map(|(b, a)| b - a)
        };
        if let (Some(a), Some(b)) = (diff(ta, sa), diff(tb, sb)) {
            out.seam = out.seam.max((a - b).abs());
        }
    }
    if !pdf_a.is_empty() && !pdf_b.is_empty() && !out.same_pdf {
        let (ra, rb) = (pdf_read::read(pdf_a), pdf_read::read(pdf_b));
        let (ca, cb) = (&ra.pages[0].texts, &rb.pages[0].texts);
        if ca.len() != cb.len() {
            return Err("another number of texts on the cover".to_owned());
        }
        for (x, y) in ca.iter().zip(cb) {
            let (wx, wy): (Vec<&str>, Vec<&str>) = (
                x.split_whitespace().collect(),
                y.split_whitespace().collect(),
            );
            if wx.len() != wy.len() {
                return Err(format!("the cover: {x:?} and {y:?}"));
            }
            for (u, v) in wx.into_iter().zip(wy) {
                match (number(u), number(v)) {
                    (Some(u), Some(v)) => out.cover = out.cover.max((u - v).abs()),
                    _ if u == v => {}
                    _ => return Err(format!("the cover: {x:?} and {y:?}")),
                }
            }
        }
    } else if pdf_a.is_empty() != pdf_b.is_empty() {
        return Err("one of them is blocked".to_owned());
    }
    Ok(out)
}

/// How far the two sides may be from each other, whether the PDF bytes are the same or not.
/// Measured over the 84 prints of the first run (`docs/DECISIONS.md`, M3-T07): 27 have the same
/// bytes; the difference between the two sides of a seam moves by 0.0035 mm at most, the length
/// of an edge by 0.44 mm, the outline of a piece with a V dart or a princess line by 5.4 mm at
/// most (the apex of the dart is where the flattening is least stable: a step more or less
/// moves it); the tube and the gores, with no dart, by under 0.4 mm. The tolerances are those
/// measures with a little room; a bigger one is a regression, or a new fact.
const PARITY_SEAM_MM: f64 = 0.01;
const PARITY_EDGE_MM: f64 = 0.5;
const PARITY_SHAPE_MM: f64 = 6.0;
const PARITY_COVER_MM: f64 = 0.1 + 1e-9;

#[test]
#[ignore = "step three of scripts/wasm-parity.mjs: compares what the module wrote with the native side"]
fn wasm_parity_compare() {
    let dir = parity_dir();
    let (mut cases, mut same) = (0, 0);
    let mut worst = Difference {
        same_pdf: true,
        ..Difference::default()
    };
    let mut problems = Vec::new();
    let names = parity_cases()
        .map(|(k, longer, size, paper)| parity_name(k, longer, size, paper))
        .chain(fan_parity_cases().map(|(name, ..)| name));
    for name in names {
        let (native, wasm) = (
            load_side(&dir, &name, "native"),
            load_side(&dir, &name, "wasm"),
        );
        cases += 1;
        match difference(&native, &wasm) {
            Ok(d) => {
                same += usize::from(d.same_pdf);
                if !d.same_pdf {
                    println!("{name}: {d:?}");
                }
                worst = worst.worst(d);
            }
            Err(why) => problems.push(format!("{name}: {why}")),
        }
    }
    println!("{cases} cases, {same} with the same PDF bytes; worst: {worst:?}");
    assert!(problems.is_empty(), "{problems:#?}");
    for (what, mm, tolerance) in [
        ("seam", worst.seam, PARITY_SEAM_MM),
        ("edge", worst.edge, PARITY_EDGE_MM),
        ("shape", worst.shape, PARITY_SHAPE_MM),
        ("cover", worst.cover, PARITY_COVER_MM),
    ] {
        assert!(mm <= tolerance, "{what}: {mm} mm apart, {worst:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// The golden garments against the files of the trial in fabric of M2 (plan M3, rule 4, as
// changed: no assertion, the smoothing of the soft lines moves them a little).

/// The golden garments at 44 on A4 and A0, with the default title, against
/// `out/prove/M2/` (outside git): prints how the seams on the cover and the lengths of the lines
/// differ. Skipped without the folder.
#[test]
#[ignore = "reports, asserts nothing: the trial files of M2 are outside git"]
fn the_golden_pdfs_against_the_trial_files_of_m2() {
    use make_golden::{GOLDEN_SIZE, Garment, golden_dir, replay, replay_edges};
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/prove/M2");
    if !folder.is_dir() {
        println!("no {}", folder.display());
        return;
    }
    for garment in Garment::ALL {
        let path = golden_dir().join(garment.dir()).join("project.json");
        let doc = serde_json::from_str(&std::fs::read_to_string(path).expect("a file"))
            .expect("a document");
        let mut engine = Engine::new();
        lang::italian(&mut engine);
        replay(&mut engine, &doc);
        replay_edges(&mut engine, &doc);
        engine.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        garments::settle(&mut engine);
        for (paper, tag) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
            engine.submit(Command::ExportPdf {
                paper,
                title: None,
                sizes: Box::default(),
            });
            engine.process();
            let bytes = engine.take_export();
            let file = folder.join(format!("{}-{tag}.pdf", garment.dir()));
            let Ok(old) = std::fs::read(&file) else {
                println!("{}: no file", file.display());
                continue;
            };
            println!(
                "{} {tag}: {} bytes now, {} in the file, same bytes {}",
                garment.dir(),
                bytes.len(),
                old.len(),
                bytes == old
            );
            let (new, old) = (pdf_read::read(&bytes), pdf_read::read(&old));
            println!("  pages {} and {}", new.pages.len(), old.pages.len());
            for (x, y) in new.pages[0].texts.iter().zip(&old.pages[0].texts) {
                if x != y {
                    println!("  cover: now {x:?}, then {y:?}");
                }
            }
            let _ = GOLDEN_SIZE;
            let rings = |pdf: &pdf_read::Pdf| -> Vec<f64> {
                pdf.pages
                    .iter()
                    .flat_map(|p| {
                        p.paths
                            .iter()
                            .filter(|p| p.is_seam())
                            .map(pdf_read::Path::length)
                    })
                    .collect()
            };
            let cuts = |pdf: &pdf_read::Pdf| -> Vec<f64> {
                pdf.pages
                    .iter()
                    .flat_map(|p| {
                        p.paths
                            .iter()
                            .filter(|p| p.is_cut())
                            .map(pdf_read::Path::length)
                    })
                    .collect()
            };
            for (what, a, b) in [
                ("seam lines", rings(&new), rings(&old)),
                ("cutting lines", cuts(&new), cuts(&old)),
            ] {
                if a.len() == b.len() {
                    let worst = a
                        .iter()
                        .zip(&b)
                        .map(|(x, y)| (x - y).abs())
                        .fold(0.0, f64::max);
                    println!(
                        "  {what}: {} paths, worst length difference {worst:.3} mm",
                        a.len()
                    );
                } else {
                    println!("  {what}: {} paths now, {} then", a.len(), b.len());
                }
            }
        }
    }
}

/// How far the length of a gathered edge read from the points of the wave that are on the
/// line may be from the length the engine says, as a share of it. The review of M3 stage C read
/// 268.465 for 269.053 (0.22%), 144.119 for 144.158 and 127.309 for 127.333: the chord from one
/// zero of the wave to the next (a quarter of a wave, 2.5 mm) cuts the corners of an edge that
/// turns, and the worst edge, the waist of the front with its dart, loses 0.22%. Twice that is
/// the threshold; the polyline of the wave is 5.8% longer than the edge, far outside it.
const WAVE_ZERO_SHARE: f64 = 0.005;

/// The skirt opened at the waist to x1.5 with "Arriccia" on, on the mirror (a half on the fold,
/// the whole of a piece drawn), read from the PDF of A0: the waist is drawn as a wave, which
/// does not measure the edge (its polyline is longer), so its length is read from the points
/// of the wave at zero offset (one in four, `WAVE_AMPLITUDE_MM` of `mou-io`), and the words
/// "arricciare da ... a ... mm" are those of the lengths of the engine.
#[test]
fn a_gathered_waist_is_read_from_the_file() {
    use make_golden::Garment;
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument {
        json: mirrored::document_json(Garment::Skirt),
    });
    engine.submit(Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    garments::settle(&mut engine);
    let view = engine.scene().pattern.view().clone();
    let hem = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve))
        .next()
        .expect("a hem");
    let waist_of = |p: &mou_core::PatternPieceView| {
        p.edges
            .iter()
            .filter(|e| e.kind == mou_core::PatternEdgeKind::Free && e.curve != hem)
            .map(|e| e.curve)
            .collect::<Vec<_>>()
    };
    let waist = *waist_of(&view.pieces[0])
        .iter()
        .find(|c| view.pieces.iter().all(|p| waist_of(p).contains(c)))
        .expect("the waist of every piece");
    let mut gesture = 100;
    for on in [false, true] {
        for p in &view.pieces {
            let edge = mou_core::EdgeKey {
                piece: p.id,
                curve: waist,
            };
            let edit = if on {
                mou_core::Edit::SetEdgeGathered { edge, on }
            } else {
                mou_core::Edit::SetEdgeSpread {
                    edge,
                    ratio: Some(1.5),
                }
            };
            gesture += 1;
            engine.submit(Command::Edit {
                edit,
                gesture: Some(mou_core::GestureId(gesture)),
            });
            engine.submit(Command::EndGesture {
                gesture: mou_core::GestureId(gesture),
            });
            garments::settle(&mut engine);
        }
    }
    let (table, _, _) = preview(&mut engine, Paper::A0);
    let (event, bytes) = export(&mut engine, Paper::A0);
    assert!(matches!(event, Event::ExportReady { .. }), "{event:?}");
    let pdf = pdf_read::read(&bytes);
    let words: Vec<&String> = pdf.pages.iter().flat_map(|p| &p.texts).collect();
    let mm = |v: f64| format!("{v:.1}").replace('.', ",");
    let seams: Vec<&pdf_read::Path> = pdf
        .pages
        .iter()
        .flat_map(|p| p.paths.iter().filter(|p| p.is_seam()))
        .collect();
    let mut found = 0;
    for piece in &table.pieces {
        for e in piece.edges.iter().filter(|e| e.curve == waist) {
            let g = e.gather.expect("gathered");
            assert!((g.from_mm / g.to_mm - 1.5).abs() < 0.01, "{g:?}");
            // The words are the lengths of the engine.
            let says = format!("arricciare da {} a {} mm", mm(g.from_mm), mm(g.to_mm));
            assert!(words.iter().any(|w| **w == says), "{says} in {words:?}");
            // The wave: eight points a wave, so a whole number of eights and one; the zeros
            // are the first, the fifth, ...
            let read = |path: &&pdf_read::Path| -> f64 {
                let zeros: Vec<DVec2> = path.pts.iter().copied().step_by(4).collect();
                zeros.windows(2).map(|w| w[0].distance(w[1])).sum()
            };
            let wave = seams
                .iter()
                .filter(|p| p.pts.len() > 8 && (p.pts.len() - 1) % 8 == 0)
                .find(|p| (read(p) - e.len_mm).abs() <= WAVE_ZERO_SHARE * e.len_mm)
                .unwrap_or_else(|| panic!("{:?}: no wave of {:.3} mm", piece.id, e.len_mm));
            assert!(
                wave.length() > 1.02 * e.len_mm,
                "the wave is drawn: {} against {}",
                wave.length(),
                e.len_mm
            );
            // And it is the length the engine opened it to, before the gathering.
            assert!(
                (e.len_mm - g.from_mm).abs() <= 0.1,
                "{} {}",
                e.len_mm,
                g.from_mm
            );
            found += 1;
        }
    }
    assert!(found >= 1, "a gathered waist");
    println!("{found} gathered edges read from the wave");
}
