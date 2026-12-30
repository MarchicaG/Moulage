//! The reference garments must not regress (M2-T32).
//!
//! For every folder `tests/golden/<garment>/` with a `project.json`, at the sizes 38, 44 and
//! 54: the document is opened as the UI does (`loadDocument`), with the margins and the hem
//! it has (the skirt: lengthened by 400 mm, 30 mm of margin on the hem), the size is
//! applied, the chain is brought to its end (curves, cut, pieces, flattening, hem, seams,
//! margins) and the table as the protocol shows it is compared with `expected.json`:
//!
//! - the number of pieces and of seams, and the printed length of every edge (0.5%);
//! - the difference of every seam (under 1 mm, always reported), read from the protocol;
//! - the error of every rim arc against its length on the body (0.5%);
//! - no warning on any piece (`tight`, `flipped`, `overlap`, `edgeOff`, `failed`) and nothing
//!   that stops the print; the notes (`snug`, `loose`) are allowed and are recorded, so that a
//!   change shows;
//! - the area of every piece (2%) and the number of sheets of A4 and A0;
//! - the PDF is exported (`%PDF-`, one page per sheet and a cover);
//! - a cascading flounce is as long as the line it is sewn to, within 1 mm.
//!
//! The tolerances are here, the numbers in `expected.json`. The numbers are written again
//! only on request: `MOU_GOLDEN_UPDATE=1 cargo test -p mou-core --test golden`, and only for
//! one garment with `MOU_GOLDEN_ONLY=<folder>` (which also checks that one alone).
//! A failure names the garment, the size, the quantity, what was expected and what was found.

#[path = "common/lang.rs"]
mod lang;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use glam::DVec2;
use mou_core::{
    Command, Document, EdgeKey, Engine, Event, FlattenIssueKind, GestureId, Mode, Paper,
    PatternView, SeamView, UiUpdate,
};
use serde::{Deserialize, Serialize};

/// The sizes every garment is checked at.
const SIZES: [u32; 3] = [38, 44, 54];
/// A seam whose sides differ by this much or more cannot be sewn, mm.
const SEAM_TOL_MM: f64 = 1.0;
/// Printed length of an edge against the recorded one.
const EDGE_REL: f64 = 0.005;
/// Printed edge against its length on the body.
const ARC_REL: f64 = 0.005;
/// Area of a piece against the recorded one.
const AREA_REL: f64 = 0.02;

/// The numbers of one piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PieceNumbers {
    name: String,
    /// Area inside the seam line, mm².
    area_mm2: f64,
    /// `null`, or the note `snug` or `loose`.
    note: Option<String>,
    /// Printed length of every edge, in the order of the outline, mm.
    edges_mm: Vec<f64>,
}

/// The numbers of one size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SizeNumbers {
    pieces: Vec<PieceNumbers>,
    seams: usize,
    /// Side 1 minus side 0 of every seam, by letter, mm.
    seam_diff_mm: Vec<f64>,
    /// The cascading flounce, where the garment has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flounce: Option<FlounceNumbers>,
    sheets_a4: usize,
    sheets_a0: usize,
}

/// The numbers of a cascading flounce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlounceNumbers {
    /// Rings of the flounce of one side of the body, and whether the other has the same.
    rings: usize,
    pair: bool,
    /// Radius of the inner edge, inner edges and outer edges of all of them, mm.
    radius_mm: f64,
    inner_mm: f64,
    outer_mm: f64,
    /// Inner edges less the line of the garment, as sewn, mm.
    diff_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expected {
    #[serde(default)]
    sizes: BTreeMap<u32, SizeNumbers>,
}

fn golden_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// The garments: every folder with a `project.json`, by name; only the one named by
/// `MOU_GOLDEN_ONLY` if it is set.
fn garments() -> Vec<String> {
    let only = std::env::var("MOU_GOLDEN_ONLY").ok();
    let mut names: Vec<String> = std::fs::read_dir(golden_dir())
        .expect("tests/golden")
        .filter_map(Result::ok)
        .filter(|e| e.path().join("project.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| only.as_ref().is_none_or(|only| only == name))
        .collect();
    names.sort();
    names
}

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

/// The garment on the body of `size`, as its document has it, in the pattern mode and
/// settled.
fn garment_at(name: &str, size: u32) -> Engine {
    let path = golden_dir().join(name).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The number each page of a PDF has among the sheets, "foglio 2 di 6"; `None` on the pages of
/// the cover, which are as many as its text takes.
fn sheet_numbers(bytes: &[u8], count: usize) -> Vec<Option<usize>> {
    let text = String::from_utf8_lossy(bytes);
    text.split("\nstream\n")
        .skip(1)
        .map(|s| {
            let page = s.split("\nendstream").next().unwrap_or(s);
            (1..=count).find(|n| page.contains(&format!(" foglio {n} di {count})")))
        })
        .collect()
}

/// Sheets of the preview on `paper` and the exported PDF checked against them.
fn sheets(engine: &mut Engine, paper: Paper, what: &str, bad: &mut Vec<String>) -> usize {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    settle(engine);
    let pages = full(engine)
        .pattern
        .and_then(|p| p.pages)
        .expect("the preview");
    if let Some(why) = pages.blocked {
        bad.push(format!("{what} {paper:?}: print blocked: {why:?}"));
    }
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let bytes = engine.take_export();
    let json = engine.write_update_json().map(str::to_owned);
    let event = json
        .and_then(|j| serde_json::from_str::<UiUpdate>(&j).ok())
        .and_then(|u| {
            u.events
                .into_iter()
                .find(|e| matches!(e, Event::ExportReady { .. } | Event::CommandRejected { .. }))
        });
    if bytes.starts_with(b"%PDF-") {
        // The cover, then every sheet of the preview once, in order; the app says them all.
        let count = pages.sheets.len();
        let found = sheet_numbers(&bytes, count);
        let covers = found.iter().take_while(|n| n.is_none()).count();
        if covers == 0 || !found[covers..].iter().copied().eq((1..=count).map(Some)) {
            bad.push(format!(
                "{what} {paper:?}: PDF pages: expected a cover and {count} sheets, found {found:?}"
            ));
        }
        let said = match event {
            Some(Event::ExportReady { pages, .. }) => pages as usize,
            _ => 0,
        };
        if said != found.len() {
            bad.push(format!(
                "{what} {paper:?}: the app says {said} pages, the PDF has {}",
                found.len()
            ));
        }
    } else {
        bad.push(format!("{what} {paper:?}: no PDF exported ({event:?})"));
    }
    pages.sheets.len()
}

fn area(ring: &[DVec2]) -> f64 {
    let mut twice = 0.0;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        twice += a.x * b.y - b.x * a.y;
    }
    twice.abs() / 2.0
}

fn points(geometry: &[f32], span: mou_core::Span) -> Vec<DVec2> {
    (span.offset..span.offset + span.count)
        .map(|i| {
            let i = 2 * i as usize;
            DVec2::new(f64::from(geometry[i]), f64::from(geometry[i + 1]))
        })
        .collect()
}

fn round(x: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    (x * k).round() / k
}

fn note_name(kind: FlattenIssueKind) -> String {
    format!("{kind:?}").to_lowercase()
}

/// The numbers of the garment as it is now; the failures that do not depend on `expected`
/// go to `bad`.
fn measure(engine: &mut Engine, what: &str, bad: &mut Vec<String>) -> (SizeNumbers, f64) {
    let update = full(engine);
    let view: PatternView = update.pattern.expect("the table");
    let geometry = engine.pattern_geometry().to_vec();
    let mut pieces = Vec::new();
    for piece in &view.pieces {
        let name = update
            .pieces
            .iter()
            .flat_map(|v| &v.pieces)
            .find(|p| p.id == piece.id)
            .map_or_else(|| format!("piece{}", piece.id.0), |p| p.name.clone());
        let note = match piece.issue {
            None => None,
            Some(k @ (FlattenIssueKind::Snug | FlattenIssueKind::Loose)) => Some(note_name(k)),
            Some(k) => {
                bad.push(format!("{what}: piece {name}: warning {}", note_name(k)));
                None
            }
        };
        if let Some(r) = piece.refused {
            bad.push(format!("{what}: piece {name}: refused {r:?}"));
        }
        // The rim arcs against their length on the body.
        if let Some(flat) = engine.scene().pattern.flat(piece.id) {
            for (k, arc) in flat.arc_len.iter().enumerate() {
                let err = (arc[1] - arc[0]).abs() / arc[0].max(1e-9);
                if err >= ARC_REL {
                    bad.push(format!(
                        "{what}: piece {name}: arc {k} on the body {:.2} mm, printed {:.2} mm ({:.2}% off, limit {:.1}%)",
                        arc[0],
                        arc[1],
                        100.0 * err,
                        100.0 * ARC_REL
                    ));
                }
            }
        } else {
            bad.push(format!("{what}: piece {name}: not flattened"));
        }
        pieces.push(PieceNumbers {
            name,
            area_mm2: round(area(&points(&geometry, piece.outline)), 1),
            note,
            edges_mm: piece.edges.iter().map(|e| round(e.len_mm, 2)).collect(),
        });
    }
    let mut worst = 0.0f64;
    let mut seam_diff_mm = Vec::new();
    for seam in &view.seams {
        let len = sewn_len(&view, engine.document(), seam, what, bad);
        for (len, sewn) in len.iter().zip(seam.sewn_mm) {
            if (len - sewn).abs() > 1e-6 {
                bad.push(format!(
                    "{what}: seam {}: a side {len:.3} mm as sewn, the seam says {sewn:.3}",
                    seam.label
                ));
            }
        }
        let diff = len[1] - len[0];
        if diff.is_nan() || diff.abs() >= SEAM_TOL_MM {
            bad.push(format!(
                "{what}: seam {}: sides differ by {diff:.3} mm (limit {SEAM_TOL_MM} mm)",
                seam.label
            ));
        }
        if diff.is_finite() {
            worst = worst.max(diff.abs());
        }
        seam_diff_mm.push(round(diff, 3));
    }
    let flounce = flounce_numbers(engine, what, bad);
    let diff = flounce.as_ref().map_or(0.0, |r| r.diff_mm.abs());
    worst = worst.max(diff);
    (
        SizeNumbers {
            pieces,
            seams: view.seams.len(),
            seam_diff_mm,
            flounce,
            sheets_a4: 0,
            sheets_a0: 0,
        },
        worst,
    )
}

/// The flounce of the garment, measured on the pieces cut and on the edges of the table.
fn flounce_numbers(engine: &Engine, what: &str, bad: &mut Vec<String>) -> Option<FlounceNumbers> {
    engine.document().edges.flounces().one()?;
    let pattern = &engine.scene().pattern;
    let set = pattern.flounces();
    let Some(own) = set.held() else {
        bad.push(format!("{what}: no flounce: {:?}", set.why_not()));
        return None;
    };
    let length = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut last = points.next().expect("a line");
        points.fold(0.0, |sum, p| {
            sum + std::mem::replace(&mut last, p).distance(p)
        })
    };
    // The inner edge of every ring is made of the stretches of the line, first in its outline.
    let (mut inner, mut outer) = (0.0, 0.0);
    for (cut, part) in set.cuts().iter().zip(own.piece.parts()) {
        let edges = &cut.piece.edges;
        let sewn = part.stretches.len();
        inner += edges[..sewn].iter().map(|e| e.len_mm).sum::<f64>();
        let angle = part.angle;
        outer += angle * (own.piece.radius_mm + own.piece.depth_mm);
    }
    let geometry = engine.pattern_geometry();
    let mut line = 0.0;
    for host in &own.host {
        let id = pattern.seam_pieces().nth(host.piece as usize);
        let piece = pattern.view().pieces.iter().find(|p| Some(p.id) == id);
        let edge = &piece.expect("a piece").edges[host.edge as usize];
        let drawn = length(&mut points(geometry, edge.span).into_iter());
        line += drawn * host.sewn_mm / host.printed_mm;
    }
    let diff = inner - line;
    if diff.is_nan() || diff.abs() >= SEAM_TOL_MM {
        bad.push(format!(
            "{what}: the flounce is {diff:.3} mm longer than its line (limit {SEAM_TOL_MM} mm)"
        ));
    }
    Some(FlounceNumbers {
        rings: set.cuts().len(),
        pair: own.pair,
        radius_mm: round(own.piece.radius_mm, 2),
        inner_mm: round(inner, 2),
        outer_mm: round(outer, 2),
        diff_mm: round(diff, 3) + 0.0,
    })
}

/// The sides of `seam` as sewn, mm: the printed length over the ratio. See [`measure`].
fn sewn_len(
    view: &PatternView,
    doc: &Document,
    seam: &SeamView,
    what: &str,
    bad: &mut Vec<String>,
) -> [f64; 2] {
    // As sewn: an opened side (a crown gathered into its armhole) is its printed length
    // over its ratio; a side not opened is printed as sewn. The ratio is the one the
    // document writes for the edge (review M3-d-1, m8: not the one the view derives, which
    // the length as sewn comes from too).
    seam.sides.map(|s| {
        view.pieces
            .iter()
            .find(|p| p.id == s.piece)
            .map_or(f64::NAN, |p| {
                let edge = &p.edges[s.edge as usize];
                let key = EdgeKey {
                    piece: p.id,
                    curve: edge.curve,
                };
                // A hem opened to a fan has its ratio derived: nothing written to read.
                let fan = doc.edges.fan(edge.curve).is_some();
                let written = if fan {
                    edge.spread
                } else {
                    doc.edges.spread(key)
                };
                if edge.spread.to_bits() != written.to_bits() {
                    bad.push(format!(
                        "{what}: seam {}: piece {:?} edge {}: opened ×{} on the table, ×{written} in the document",
                        seam.label, p.id, s.edge, edge.spread
                    ));
                }
                edge.len_mm / written
            })
    })
}

fn close(expected: f64, found: f64, rel: f64) -> bool {
    (found - expected).abs() <= rel * expected.abs().max(1e-9)
}

/// What differs between the recorded numbers and the found ones.
fn compare(what: &str, expected: &SizeNumbers, found: &SizeNumbers, bad: &mut Vec<String>) {
    if expected.pieces.len() != found.pieces.len() {
        bad.push(format!(
            "{what}: pieces: expected {}, found {}",
            expected.pieces.len(),
            found.pieces.len()
        ));
    }
    for (e, f) in expected.pieces.iter().zip(&found.pieces) {
        let p = &e.name;
        if e.name != f.name {
            bad.push(format!(
                "{what}: piece name: expected {}, found {}",
                e.name, f.name
            ));
        }
        if !close(e.area_mm2, f.area_mm2, AREA_REL) {
            bad.push(format!(
                "{what}: {p}: area: expected {} mm2, found {} mm2 (limit {}%)",
                e.area_mm2,
                f.area_mm2,
                100.0 * AREA_REL
            ));
        }
        if e.note != f.note {
            bad.push(format!(
                "{what}: {p}: note: expected {:?}, found {:?}",
                e.note, f.note
            ));
        }
        if e.edges_mm.len() == f.edges_mm.len() {
            for (k, (a, b)) in e.edges_mm.iter().zip(&f.edges_mm).enumerate() {
                if !close(*a, *b, EDGE_REL) {
                    bad.push(format!(
                        "{what}: {p}: edge {k} length: expected {a} mm, found {b} mm (limit {}%)",
                        100.0 * EDGE_REL
                    ));
                }
            }
        } else {
            bad.push(format!(
                "{what}: {p}: edges: expected {}, found {}",
                e.edges_mm.len(),
                f.edges_mm.len()
            ));
        }
    }
    if expected.seams != found.seams {
        bad.push(format!(
            "{what}: seams: expected {}, found {}",
            expected.seams, found.seams
        ));
    }
    match (&expected.flounce, &found.flounce) {
        (Some(e), Some(f)) => {
            let same = (e.rings, e.pair) == (f.rings, f.pair)
                && close(e.radius_mm, f.radius_mm, EDGE_REL)
                && close(e.inner_mm, f.inner_mm, EDGE_REL)
                && close(e.outer_mm, f.outer_mm, EDGE_REL);
            if !same {
                bad.push(format!("{what}: flounce: expected {e:?}, found {f:?}"));
            }
        }
        (None, None) => {}
        (e, f) => bad.push(format!("{what}: flounce: expected {e:?}, found {f:?}")),
    }
    if expected.sheets_a4 != found.sheets_a4 {
        bad.push(format!(
            "{what}: sheets A4: expected {}, found {}",
            expected.sheets_a4, found.sheets_a4
        ));
    }
    if expected.sheets_a0 != found.sheets_a0 {
        bad.push(format!(
            "{what}: sheets A0: expected {}, found {}",
            expected.sheets_a0, found.sheets_a0
        ));
    }
}

#[test]
fn the_reference_garments_do_not_regress() {
    let update = std::env::var_os("MOU_GOLDEN_UPDATE").is_some();
    let names = garments();
    assert!(!names.is_empty(), "no garment in tests/golden");
    let mut bad: Vec<String> = Vec::new();
    let mut worst = 0.0f64;
    let mut count = 0;
    for name in &names {
        let path = golden_dir().join(name).join("expected.json");
        let recorded: Expected = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            }
            Err(_) if update => Expected::default(),
            Err(e) => {
                bad.push(format!(
                    "{name}: no expected.json ({e}); MOU_GOLDEN_UPDATE=1 writes it"
                ));
                continue;
            }
        };
        let mut next = Expected::default();
        for size in SIZES {
            let what = format!("{name} {size}");
            let mut engine = garment_at(name, size);
            let (mut found, seam_worst) = measure(&mut engine, &what, &mut bad);
            found.sheets_a4 = sheets(&mut engine, Paper::A4, &what, &mut bad);
            found.sheets_a0 = sheets(&mut engine, Paper::A0, &what, &mut bad);
            worst = worst.max(seam_worst);
            count += 1;
            let notes: Vec<_> = found
                .pieces
                .iter()
                .filter_map(|p| p.note.as_ref().map(|n| format!("{} {n}", p.name)))
                .collect();
            println!(
                "{what}: {} pieces, {} seams, worst seam {seam_worst:.3} mm, A4 {} A0 {}, notes {notes:?}",
                found.pieces.len(),
                found.seams,
                found.sheets_a4,
                found.sheets_a0,
            );
            if update {
                next.sizes.insert(size, found);
            } else if let Some(expected) = recorded.sizes.get(&size) {
                compare(&what, expected, &found, &mut bad);
            } else {
                bad.push(format!("{what}: size not in expected.json"));
            }
        }
        if update {
            let mut text = serde_json::to_string_pretty(&next).expect("json");
            text.push('\n');
            std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }
    println!(
        "GOLDEN garments={} sizes={} worst_seam_mm={worst:.3}",
        names.len(),
        count / names.len().max(1)
    );
    let mut report = String::new();
    for b in &bad {
        let _ = writeln!(report, "  {b}");
    }
    assert!(bad.is_empty(), "golden garments regressed:\n{report}");
}
