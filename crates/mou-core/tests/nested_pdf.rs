//! Several sizes of a garment nested in one PDF (M5-T09, D111): `exportPdf` with `sizes`.
//!
//! What is checked is read **from the file** (`common/pdf_read.rs`), against what the engine
//! of each size alone has on its table (the cutting line of every piece in its own frame,
//! the image of its seed):
//!
//! - one size asked is the PDF of that size, byte for byte;
//! - on four golden garments at 42-44-46 and at 38-54, on A0 and on A4: every piece of every
//!   size is drawn whole, its cutting line that of the size alone (within 0.01 mm, moved and
//!   turned as the sheet places it), the same as in the PDF of that size alone; the seeds of
//!   the sizes of a piece fall on one point of the sheet (within 0.01 mm); each size in a line
//!   of its own, the largest continuous; its number written on the sheet; on A0 nothing out
//!   of the printable area; the seams of every size within 1 mm;
//! - the refusals: a size blocked, a size that is not of the table; the table shown untouched.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{
    Command, Engine, Event, GestureId, Mode, NotPrintable, Paper, PieceId, RejectReason,
    SizesRefusal,
};
use pdf_read::Pdf;

/// A point of a piece against the one drawn, mm.
const POINT_MM: f64 = 0.01;
/// The width of the cutting line, mm.
const CUT_MM: f64 = 0.35;
/// The width of the line of the fold, mm.
const FOLD_MM: f64 = 0.5;

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(json: String, size: u32) -> Engine {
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
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let _ = engine.write_update_json();
    engine
}

fn events(engine: &mut Engine) -> Vec<Event> {
    let Some(json) = engine.write_update_json().map(str::to_owned) else {
        return Vec::new();
    };
    let update: serde_json::Value = serde_json::from_str(&json).expect("json");
    update["events"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|e| serde_json::from_value(e.clone()).expect("an event"))
                .collect()
        })
        .unwrap_or_default()
}

/// `exportPdf` in one update (no clock: the check runs at once): its events and bytes.
fn export(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> (Vec<Event>, Vec<u8>) {
    let _ = events(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let events = events(engine);
    (events, engine.take_export())
}

fn ready(engine: &mut Engine, paper: Paper, sizes: &[u32], what: &str) -> Vec<u8> {
    let (events, bytes) = export(engine, paper, sizes);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::ExportReady { .. })),
        "{what}: {events:?}"
    );
    assert!(bytes.starts_with(b"%PDF-"), "{what}");
    bytes
}

fn refused(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> SizesRefusal {
    let (events, bytes) = export(engine, paper, sizes);
    assert_eq!(bytes.len(), 0, "no bytes when refused");
    events
        .iter()
        .find_map(|e| match e {
            Event::CommandRejected {
                reason: RejectReason::SizesNotPrintable,
                sizes: Some(why),
                ..
            } => Some(why.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no refusal: {events:?}"))
}

/// A piece of a size as its table has it: the cutting line in its frame (closed), the stretch
/// on the fold, the image of the seed.
struct Shape {
    id: PieceId,
    cut: Vec<DVec2>,
    fold: Option<[DVec2; 2]>,
    seed: DVec2,
}

/// A size alone: its pieces in the order of the seams, and its PDF on each paper.
struct Alone {
    size: u32,
    shapes: Vec<Shape>,
    pdf_a0: Pdf,
    pdf_a4: Pdf,
}

fn single_pdf(engine: &mut Engine, paper: Paper, what: &str) -> Vec<u8> {
    let _ = events(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let events = events(engine);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::ExportReady { .. })),
        "{what}: {events:?}"
    );
    engine.take_export()
}

fn alone(name: &str, size: u32) -> Alone {
    let what = format!("{name} {size}");
    let mut engine = load(golden(name), size);
    let pattern = &engine.scene().pattern;
    let shapes = pattern
        .seam_pieces()
        .map(|id| {
            let cut = pattern.cut_line(id).expect("a cutting line");
            let seed = engine.document().pieces.get(id).expect("the piece").seed;
            Shape {
                id,
                cut: cut.points.clone(),
                fold: cut.fold,
                seed: pattern
                    .seed_image(id, seed, &engine.scene().body)
                    .unwrap_or_else(|| panic!("{what}: the seed of {id:?}")),
            }
        })
        .collect();
    let worst = pattern.worst_seam_mm();
    assert!(worst < 1.0, "{what}: a seam off by {worst} mm");
    let pdf_a0 = pdf_read::read(&single_pdf(&mut engine, Paper::A0, &what));
    let pdf_a4 = pdf_read::read(&single_pdf(&mut engine, Paper::A4, &what));
    Alone {
        size,
        shapes,
        pdf_a0,
        pdf_a4,
    }
}

fn turn(quarter: bool, p: DVec2) -> DVec2 {
    if quarter { DVec2::new(-p.y, p.x) } else { p }
}

/// Whether segment `k` of the cutting line lies on the fold, as the writer says it.
fn on_fold(shape: &Shape, k: usize) -> bool {
    let Some([start, end]) = shape.fold else {
        return false;
    };
    let len = start.distance(end);
    if len <= 0.0 {
        return false;
    }
    let along = (end - start) / len;
    let near = |x: DVec2| {
        let d = x - start;
        d.perp_dot(along).abs() <= 0.01 && d.dot(along) >= -0.01 && d.dot(along) <= len + 0.01
    };
    near(shape.cut[k]) && near(shape.cut[k + 1])
}

/// A stretch of the cutting line of a piece found on a page: the page, the turn, where the
/// origin of the frame of the piece is on the page, and the dash of the line.
struct Found {
    page: usize,
    quarter: bool,
    origin: DVec2,
    dash: Vec<f64>,
}

/// Where the printable area of page `page` starts in the plane of the layout, from its label
/// ("B3 · foglio 5 di 14": row B, column 3), and how wide its border is: a point of the plane
/// is at `p - corner + border` on the page.
fn page_place(pdf: &Pdf, page: usize) -> (DVec2, f64) {
    let a4 = pdf.paper_mm.x < 300.0;
    let (step, border) = if a4 {
        (DVec2::new(184.0, 271.0), 8.0)
    } else {
        (DVec2::new(821.0, 1169.0), 10.0)
    };
    let label = pdf.pages[page]
        .texts
        .iter()
        .find(|t| t.contains("foglio"))
        .expect("the label of the sheet");
    let code = label.split(' ').next().expect("a code");
    let row = code
        .chars()
        .take_while(char::is_ascii_uppercase)
        .fold(0_u32, |r, c| r * 26 + (u32::from(c) - u32::from('A') + 1))
        - 1;
    let col: u32 = code
        .trim_start_matches(|c: char| c.is_ascii_uppercase())
        .parse()
        .expect("a column");
    (
        DVec2::new(f64::from(col - 1) * step.x, f64::from(row) * step.y),
        border,
    )
}

/// The paths of the sheets that are stretches of the cutting line of `shape`, point for
/// point, moved and turned, all with the frame of the piece at one place of the plane of the
/// layout (that of its longest stretch: a short one may fit elsewhere too). Every segment of
/// the cutting line but those on the fold must be in one of them.
fn find(pdf: &Pdf, shape: &Shape, what: &str) -> Vec<Found> {
    let n = shape.cut.len() - 1;
    // Every way each path fits: (page, path, k0, turn, origin on the page).
    let mut fits_all: Vec<(usize, usize, usize, bool, DVec2)> = Vec::new();
    for (page, sheet) in pdf.pages.iter().enumerate().skip(1) {
        for (index, path) in sheet.paths.iter().enumerate() {
            if path.rect
                || path.gray != 0.0
                || path.pts.len() < 2
                || (path.width_mm - CUT_MM).abs() > 1e-3
            {
                continue;
            }
            let p = &path.pts;
            for quarter in [false, true] {
                for k0 in 0..n {
                    let origin = p[0] - turn(quarter, shape.cut[k0]);
                    let fits = p.iter().enumerate().all(|(j, &q)| {
                        (turn(quarter, shape.cut[(k0 + j) % n]) + origin - q).length() <= POINT_MM
                    });
                    if fits {
                        fits_all.push((page, index, k0, quarter, origin));
                    }
                }
            }
        }
    }
    let in_plane = |page: usize, origin: DVec2| {
        let (corner, border) = page_place(pdf, page);
        origin - DVec2::splat(border) + corner
    };
    let points = |page: usize, index: usize| pdf.pages[page].paths[index].pts.len();
    let Some(&(page, index, _, quarter, origin)) = fits_all
        .iter()
        .max_by_key(|&&(page, index, ..)| points(page, index))
    else {
        panic!("{what} {:?}: not drawn", shape.id);
    };
    let _ = index;
    let place = in_plane(page, origin);
    let mut covered = vec![false; n];
    let mut found = Vec::new();
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for &(page, index, k0, q, origin) in &fits_all {
        if q != quarter
            || in_plane(page, origin).distance(place) > POINT_MM
            || taken.contains(&(page, index))
        {
            continue;
        }
        taken.push((page, index));
        for j in 0..points(page, index) - 1 {
            covered[(k0 + j) % n] = true;
        }
        found.push(Found {
            page,
            quarter,
            origin,
            dash: pdf.pages[page].paths[index].dash_mm.clone(),
        });
    }
    // Every segment drawn, but those on the fold: there the fabric is folded, not cut.
    let missing: Vec<usize> = (0..n)
        .filter(|&k| !covered[k] && !on_fold(shape, k))
        .collect();
    assert!(
        missing.is_empty(),
        "{what} {:?}: segments {missing:?} of {n} not drawn",
        shape.id
    );
    let cut_on_fold: Vec<usize> = (0..n)
        .filter(|&k| covered[k] && on_fold(shape, k))
        .collect();
    assert!(
        cut_on_fold.is_empty(),
        "{what} {:?}: segments {cut_on_fold:?} cut along the fold",
        shape.id
    );
    found
}

/// Every point of the cutting line of `shape`, where it is `found`, in the printable area of
/// a sheet of A0.
fn inside_a0(nested: &Pdf, shape: &Shape, found: &[Found], label: &str) {
    let lo = DVec2::splat(10.0 - 1e-3);
    let hi = nested.paper_mm - DVec2::splat(10.0 - 1e-3);
    for f in found {
        for &p in &shape.cut {
            let q = turn(f.quarter, p) + f.origin;
            assert!(
                q.cmpge(lo).all() && q.cmple(hi).all(),
                "{label} {:?}: {q} off the sheet",
                shape.id
            );
        }
    }
}

/// The sizes `sizes` of `name` nested on `paper`, read against each size alone; how many
/// sheets showed a piece on the fold with all its sizes.
fn check_nested(name: &str, sizes: &[u32], paper: Paper, alones: &[Alone]) -> usize {
    let what = format!("{name} {sizes:?} {paper:?}");
    let mut engine = load(golden(name), 40);
    let nested = pdf_read::read(&ready(&mut engine, paper, sizes, &what));
    // From the largest: the first layer is continuous.
    let mut order: Vec<&Alone> = sizes
        .iter()
        .map(|s| {
            alones
                .iter()
                .find(|a| a.size == *s)
                .expect("the size alone")
        })
        .collect();
    order.sort_by_key(|a| std::cmp::Reverse(a.size));
    let mut dashes: Vec<Vec<f64>> = Vec::new();
    let mut founds: Vec<Vec<Vec<Found>>> = Vec::new();
    for (k, size) in order.iter().enumerate() {
        let label = format!("{what} at {}", size.size);
        let single = if paper == Paper::A0 {
            &size.pdf_a0
        } else {
            &size.pdf_a4
        };
        let mut dash: Option<&Vec<f64>> = None;
        let mut of_size = Vec::new();
        for shape in &size.shapes {
            // The same cutting line as the size alone prints.
            find(single, shape, &format!("{label} alone"));
            let found = find(&nested, shape, &label);
            if paper == Paper::A0 {
                inside_a0(&nested, shape, &found, &label);
            }
            of_size.push(found);
        }
        for f in of_size.iter().flatten() {
            match dash {
                None => dash = Some(&f.dash),
                Some(d) => assert_eq!(d, &f.dash, "{label}: one line for the size"),
            }
        }
        let dash = dash.expect("a line").clone();
        assert_eq!(
            dash.is_empty(),
            k == 0,
            "{label}: the largest is continuous"
        );
        assert!(!dashes.contains(&dash), "{label}: the line of another size");
        dashes.push(dash);
        assert!(
            nested
                .pages
                .iter()
                .skip(1)
                .any(|p| p.texts.iter().any(|t| *t == size.size.to_string())),
            "{label}: its number is not written"
        );
        founds.push(of_size);
    }
    // The seeds of the sizes of each piece on one point of every sheet that has them all.
    let mut folds = 0;
    for (i, shape) in order[0].shapes.iter().enumerate() {
        let mut pages: Vec<usize> = founds[0][i].iter().map(|f| f.page).collect();
        pages.dedup();
        let mut compared = 0;
        for page in pages {
            let seeds: Vec<DVec2> = order
                .iter()
                .zip(&founds)
                .filter_map(|(a, of_size)| {
                    let f = of_size[i].iter().find(|f| f.page == page)?;
                    Some(turn(f.quarter, a.shapes[i].seed) + f.origin)
                })
                .collect();
            if seeds.len() < order.len() {
                continue;
            }
            if shape.fold.is_none() {
                for s in &seeds[1..] {
                    assert!(
                        s.distance(seeds[0]) <= POINT_MM,
                        "{what} {:?}: the seeds are {} mm apart",
                        shape.id,
                        s.distance(seeds[0])
                    );
                }
                compared += 1;
                continue;
            }
            check_fold(&what, &nested, (page, i), (&order, &founds), seeds[0]);
            folds += 1;
            compared += 1;
        }
        assert!(
            compared > 0,
            "{what} {:?}: no sheet with every size",
            shape.id
        );
    }
    folds
}

/// A piece on the fold, on sheet `page`, with all its sizes (`order`, from the largest, and
/// where each is found): the folds of all sizes on one line, the seeds on one point along it
/// (`seed`, that of the largest), the line of the fold drawn over all of them, and nothing of
/// any size cut along it.
fn check_fold(
    what: &str,
    nested: &Pdf,
    (page, i): (usize, usize),
    (order, founds): (&[&Alone], &[Vec<Vec<Found>>]),
    seed: DVec2,
) {
    // On the fold: the folds of all sizes on one line, the seeds on one point along it.
    let place = |of_size: &Vec<Vec<Found>>, p: DVec2| {
        let f = of_size[i]
            .iter()
            .find(|f| f.page == page)
            .expect("on the page");
        turn(f.quarter, p) + f.origin
    };
    let [f0, f1] = order[0].shapes[i]
        .fold
        .expect("a fold")
        .map(|p| place(&founds[0], p));
    let along = (f1 - f0).normalize();
    for (a, of_size) in order.iter().zip(founds).skip(1) {
        let fold = a.shapes[i].fold.expect("a fold in every size");
        for end in fold {
            let off = (place(of_size, end) - f0).perp_dot(along);
            assert!(
                off.abs() <= POINT_MM,
                "{what} {:?}: the fold of the {} is {off} mm off that of the {}",
                order[0].shapes[i].id,
                a.size,
                order[0].size
            );
        }
        let gap = (place(of_size, a.shapes[i].seed) - seed).dot(along);
        assert!(
            gap.abs() <= POINT_MM,
            "{what} {:?}: the seeds of the {} are {gap} mm apart along the fold",
            order[0].shapes[i].id,
            a.size
        );
    }
    // The line of the fold drawn covers the fold of every size.
    let drawn: Vec<f64> = nested.pages[page]
        .paths
        .iter()
        .filter(|p| {
            (p.width_mm - FOLD_MM).abs() <= 1e-3
                && p.pts
                    .iter()
                    .all(|&q| (q - f0).perp_dot(along).abs() <= POINT_MM)
        })
        .flat_map(|p| p.pts.iter().map(|&q| (q - f0).dot(along)))
        .collect();
    let (low, high) = drawn
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &t| {
            (l.min(t), h.max(t))
        });
    // (A sheet of A4 may show the piece and not its fold.)
    for (a, of_size) in order.iter().zip(founds).filter(|_| !drawn.is_empty()) {
        for end in a.shapes[i].fold.expect("a fold") {
            let t = (place(of_size, end) - f0).dot(along);
            assert!(
                t >= low - POINT_MM && t <= high + POINT_MM,
                "{what} {:?}: the fold of the {} reaches {t}, the line drawn {low}..{high}",
                order[0].shapes[i].id,
                a.size
            );
        }
    }
    // Nothing of any size is cut along the line of the fold.
    let on_line = |q: DVec2| (q - f0).perp_dot(along).abs() <= POINT_MM;
    for path in &nested.pages[page].paths {
        if path.rect || (path.width_mm - CUT_MM).abs() > 1e-3 {
            continue;
        }
        for w in path.pts.windows(2) {
            assert!(
                !(on_line(w[0]) && on_line(w[1])),
                "{what} {:?}: a cut along the fold at {} {}",
                order[0].shapes[i].id,
                w[0],
                w[1]
            );
        }
    }
}

#[test]
fn the_sizes_of_four_garments_lie_on_their_seeds() {
    for name in ["gonna-guidata", "gonna", "corpetto", "abito"] {
        let alones: Vec<Alone> = [38, 42, 44, 46, 54].map(|s| alone(name, s)).into();
        let mut folds = 0;
        for sizes in [&[42, 44, 46][..], &[38, 54][..]] {
            for paper in [Paper::A0, Paper::A4] {
                folds += check_nested(name, sizes, paper, &alones);
            }
        }
        // The front of the guided skirt is cut on the fold (G1 of the review of M5).
        if name == "gonna-guidata" {
            assert!(folds > 0, "{name}: no fold compared");
        }
    }
}

#[test]
fn one_size_is_the_print_of_that_size() {
    for name in ["gonna-guidata", "abito"] {
        let mut at_44 = load(golden(name), 44);
        let mut shown = load(golden(name), 38);
        for paper in [Paper::A4, Paper::A0] {
            let single = single_pdf(&mut at_44, paper, name);
            let nested = ready(&mut shown, paper, &[44], name);
            assert!(single == nested, "{name} {paper:?}: not the PDF of the 44");
        }
    }
}

/// The corpetto with its front opened along the line 0: at 38 to 44 the opening does not fit
/// the piece and the print stops; from 46 it does.
fn opened_bodice() -> String {
    let mut doc: serde_json::Value = serde_json::from_str(&golden("corpetto")).expect("json");
    doc["edges"] = serde_json::json!({ "spreads": [{ "piece": 0, "curve": 0, "ratio": 2.0 }] });
    doc.to_string()
}

#[test]
fn a_size_that_does_not_print_refuses_the_print() {
    let mut engine = load(opened_bodice(), 48);
    let why = refused(&mut engine, Paper::A0, &[46, 44, 48]);
    let SizesRefusal::Blocked {
        size: 44,
        why: NotPrintable::SpreadRefused { .. },
    } = why
    else {
        panic!("{why:?}");
    };
    ready(&mut engine, Paper::A0, &[46, 48, 54], "from 46");
    // The refusal as the UI reads it.
    let _ = events(&mut engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(vec![38, 54]),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    assert!(
        json.contains(r#""reason":"sizesNotPrintable""#)
            && json
                .contains(r#""sizes":{"type":"blocked","size":38,"why":{"type":"spreadRefused""#),
        "{json}"
    );
}

#[test]
fn a_size_not_of_the_table_is_refused() {
    let mut engine = load(golden("gonna-guidata"), 44);
    assert_eq!(
        refused(&mut engine, Paper::A0, &[44, 45]),
        SizesRefusal::UnknownSize { size: 45 }
    );
    assert_eq!(
        refused(&mut engine, Paper::A0, &[36]),
        SizesRefusal::UnknownSize { size: 36 }
    );
}

fn now_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

#[test]
fn with_a_clock_the_print_waits_for_the_check_and_the_table_stays() {
    let mut engine = load(golden("gonna-guidata"), 44);
    engine.set_clock(Some(now_ms));
    let table = engine.pattern_geometry().to_vec();
    let _ = events(&mut engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(vec![42, 46]),
    });
    engine.process();
    assert!(events(&mut engine).is_empty(), "the check takes slices");
    let mut got = None;
    for _ in 0..10_000 {
        engine.process();
        assert_eq!(engine.pattern_geometry(), &table[..], "the table moved");
        if let Some(e) = events(&mut engine)
            .into_iter()
            .find(|e| matches!(e, Event::ExportReady { .. }))
        {
            got = Some(e);
            break;
        }
    }
    let Some(Event::ExportReady { sizes, size, .. }) = got else {
        panic!("no print");
    };
    assert_eq!((sizes, size), (vec![42, 46], None));
    assert!(engine.take_export().starts_with(b"%PDF-"));
}

/// The skirt with its waist opened to x1.5 and gathered, on every piece, at `size`.
fn gathered_skirt(size: u32) -> Engine {
    let mut engine = load(golden("gonna"), size);
    let view = engine.scene().pattern.view().clone();
    let hem = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve))
        .next()
        .expect("a hem");
    let free_on = |p: &mou_core::PatternPieceView| -> Vec<mou_core::CurveId> {
        p.edges
            .iter()
            .filter(|e| e.kind == mou_core::PatternEdgeKind::Free && e.curve != hem)
            .map(|e| e.curve)
            .collect()
    };
    let waist = *free_on(&view.pieces[0])
        .iter()
        .find(|c| view.pieces.iter().all(|p| free_on(p).contains(c)))
        .expect("the waist of every piece");
    let mut gesture = 100;
    for gathered in [false, true] {
        for p in &view.pieces {
            let edge = mou_core::EdgeKey {
                piece: p.id,
                curve: waist,
            };
            let edit = if gathered {
                mou_core::Edit::SetEdgeGathered { edge, on: true }
            } else {
                mou_core::Edit::SetEdgeSpread {
                    edge,
                    ratio: Some(1.5),
                }
            };
            gesture += 1;
            engine.submit(Command::Edit {
                edit,
                gesture: Some(GestureId(gesture)),
            });
            engine.submit(Command::EndGesture {
                gesture: GestureId(gesture),
            });
        }
    }
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let _ = engine.write_update_json();
    engine
}

/// The words of a page, as one line.
fn words(page: &pdf_read::Page) -> String {
    page.texts.join(" ")
}

/// M1 of the review of M5: a free edge gathered is gathered to the length of each size; the
/// nested sheet says it once per size on the cover, and sends there from the piece.
#[test]
fn a_gathered_waist_says_each_size_on_the_cover() {
    let mut said = Vec::new();
    for size in [42, 46] {
        let mut engine = gathered_skirt(size);
        let single = pdf_read::read(&single_pdf(&mut engine, Paper::A0, "alone"));
        let on_pieces: Vec<String> = single.pages[1..]
            .iter()
            .flat_map(|p| {
                p.texts
                    .iter()
                    .filter(|t| t.starts_with("arricciare da"))
                    .cloned()
            })
            .collect();
        assert!(!on_pieces.is_empty(), "{size}: a gathered waist");
        said.push((size, on_pieces));
    }
    assert_ne!(
        said[0].1, said[1].1,
        "the waist is gathered to another length"
    );
    let mut engine = gathered_skirt(44);
    let nested = pdf_read::read(&ready(&mut engine, Paper::A0, &[42, 46], "gathered"));
    let cover = words(&nested.pages[0]);
    for (size, texts) in &said {
        for t in texts {
            assert!(
                cover.contains(&format!("taglia {size} {t}")),
                "the cover does not say {t} for the {size}: {cover}"
            );
        }
    }
    let sheets: Vec<String> = nested.pages[1..].iter().map(words).collect();
    assert!(
        sheets.iter().all(|w| !w.contains("arricciare da")),
        "a length of one size on the piece"
    );
    assert!(
        sheets
            .iter()
            .any(|w| w.contains("arricciare: vedi copertina")),
        "the piece sends to the cover"
    );
}
