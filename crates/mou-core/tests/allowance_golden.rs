//! The cutting lines of the reference garments (M2-T22): skirt and bodice of `tests/golden/`
//! at the sizes 38, 44 and 54.
//!
//! Only what holds whatever the lines of the garments are exactly (they are being worked
//! on): with the margins of a garment that is sewn (seams 10, hem 30, centre on the fold),
//! with one margin all round and with a wider one, every piece has a cutting line that is a
//! simple polygon around its seam line, at the margin of each edge away from the corners;
//! wider margins give a larger pattern; every dart whose mouth is open has a cap, pressed
//! towards the centre of the body or downwards; every notch of the seams is on the cutting
//! line, or a mark; the same bytes from any workspace. The numbers are printed, not pinned.
//!
//! The test that is ignored writes the pictures to look at, in `target/margini/`.
//!
//! Kept here for the reason `piece_golden.rs` is: this crate is the first that has the
//! documents, the engine and the pieces together.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[path = "../../mou-pattern/tests/allowance_common/mod.rs"]
mod allowance_common;

use std::fmt::Write as _;

use allowance_common::{GRID_TOL_MM, Stats, area, check, distance_to_line, sides};
use glam::{DVec2, DVec3};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NOTCH_LEN_MM, NotchMark, NotchMarkKind, Pressed,
    centre_x, cut_line, notch_marks,
};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{SeamInput, SeamTable, letters, seams};

/// The margins of the garments as they would be sewn, mm.
const SEAM_MM: f64 = 10.0;
const HEM_MM: f64 = 30.0;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A new engine with `garment` on the body of `size`, every curve exact and the cut made.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// A piece of the document, flattened and outlined.
struct Part {
    id: u32,
    name: String,
    region: u32,
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    outline: PatternPiece,
}

/// The pieces of the document in the order of their ids.
fn parts_of(engine: &Engine, what: &str) -> Vec<Part> {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let mut ws = PieceWorkspace::new();
    let mut job = FlattenJob::new();
    let mut outline_ws = OutlineWorkspace::new();
    engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
            let mut pos: Vec<DVec3> = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            assert_eq!(
                job.start(&mesh, &pos, None),
                Ok(()),
                "{what} {}",
                piece.name
            );
            assert!(job.advance(u32::MAX), "{what} {}", piece.name);
            let mut printed = PatternPiece::new();
            outline(&mesh, job.flat(), &mut outline_ws, &mut printed);
            assert!(!printed.is_empty(), "{what} {}", piece.name);
            Part {
                id: piece.id.0,
                name: piece.name.to_owned(),
                region,
                mesh,
                pos,
                outline: printed,
            }
        })
        .collect()
}

fn seam_table(parts: &[Part]) -> SeamTable {
    let inputs: Vec<SeamInput<'_>> = parts
        .iter()
        .map(|part| SeamInput {
            id: part.id,
            region: part.region,
            mesh: &part.mesh,
            outline: &part.outline,
            base: &part.outline,
            centre: &[],
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    table
}

/// The margins of piece `p` as it would be sewn: 10 mm on what is sewn to another piece
/// and on the free edges (waist, neck, armhole); 30 mm on the lowest of those that run
/// across the piece (the hem); none on the one that runs up and down nearest to the centre
/// of the body (the centre, cut on the fold).
fn sewn(parts: &[Part], table: &SeamTable, p: usize) -> Vec<f64> {
    let part = &parts[p];
    let piece = &part.outline;
    let centre = centre_x(&part.mesh, &part.pos, piece);
    let free: Vec<usize> = (0..piece.edges.len())
        .filter(|&e| piece.edges[e].kind != RimKind::Dart && table.seam_of(p, e).is_none())
        .collect();
    let across = |e: usize| {
        let points = piece.edge_points(e);
        let span = points[points.len() - 1] - points[0];
        span.x.abs() > span.y.abs()
    };
    let mean = |e: usize| {
        let points = piece.edge_points(e);
        points.iter().sum::<DVec2>() / points.len() as f64
    };
    // The hem: the line the lowest of the free edges across the piece runs along (a dart
    // divides it into two edges).
    let hem = free
        .iter()
        .copied()
        .filter(|&e| across(e))
        .max_by(|&a, &b| mean(a).y.total_cmp(&mean(b).y))
        .map(|e| piece.edges[e].curve);
    let fold = free
        .iter()
        .copied()
        .filter(|&e| !across(e))
        .min_by(|&a, &b| {
            (mean(a).x - centre)
                .abs()
                .total_cmp(&(mean(b).x - centre).abs())
        });
    (0..piece.edges.len())
        .map(|e| {
            if piece.edges[e].kind == RimKind::Dart || Some(e) == fold {
                0.0
            } else if Some(piece.edges[e].curve) == hem {
                HEM_MM
            } else {
                SEAM_MM
            }
        })
        .collect()
}

/// The cutting line of `part` for `widths`, checked; made twice, the second time from a
/// workspace that has just made another, to the same bytes.
fn cut_of(
    what: &str,
    part: &Part,
    widths: &[f64],
    ws: &mut AllowanceWorkspace,
) -> (CutLine, Stats) {
    let allowances = Allowances {
        widths,
        centre_x: centre_x(&part.mesh, &part.pos, &part.outline),
        centre: &[],
    };
    let mut line = CutLine::new();
    assert_eq!(
        cut_line(
            &part.outline,
            allowances,
            &mut AllowanceWorkspace::new(),
            &mut line
        ),
        Ok(()),
        "{what}"
    );
    let stats = check(what, &part.outline, widths, &line);
    let mut again = CutLine::new();
    assert_eq!(cut_line(&part.outline, allowances, ws, &mut again), Ok(()));
    assert_eq!(again, line, "{what}: not the same from a used workspace");
    (line, stats)
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_reference_garments_have_cutting_lines() {
    let mut ws = AllowanceWorkspace::new();
    let mut marks: Vec<NotchMark> = Vec::new();
    let mut worst_off: f64 = 0.0;
    let mut worst_depth: f64 = 0.0;
    let mut most_points = 0;
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &format!("{garment:?} {size}"));
            let table = seam_table(&parts);
            for (p, part) in parts.iter().enumerate() {
                let what = format!("{garment:?} {size} {}", part.name);
                let piece = &part.outline;
                let centre = centre_x(&part.mesh, &part.pos, piece);
                assert!(centre.is_finite(), "{what}: no centre");
                let widths = sewn(&parts, &table, p);
                let (line, stats) = cut_of(&what, part, &widths, &mut ws);
                let clock = std::time::Instant::now();
                let allowances = Allowances {
                    widths: &widths,
                    centre_x: centre,
                    centre: &[],
                };
                let mut timed = CutLine::new();
                cut_line(piece, allowances, &mut ws, &mut timed).expect("a cutting line");
                let took = clock.elapsed();
                println!(
                    "{what}: {} points of outline, margins {widths:?} -> {} points, {} of {} \
                     samples away from corners, off by {:.6} mm at most, reach {:.2} margins, \
                     {:.0} cm2 added, {} caps, {took:?}",
                    piece.points.len() - 1,
                    stats.points,
                    stats.plain,
                    stats.samples,
                    stats.off_mm,
                    stats.reach,
                    stats.added_mm2 / 100.0,
                    line.darts.len()
                );
                worst_off = worst_off.max(stats.off_mm);
                most_points = most_points.max(stats.points);
                assert!(stats.plain > 0, "{what}: {stats:?}");
                // The box of the cutting line holds that of the piece.
                assert!(
                    line.bbox[0].cmple(piece.bbox[0] + GRID_TOL_MM).all(),
                    "{what}"
                );
                assert!(
                    line.bbox[1].cmpge(piece.bbox[1] - GRID_TOL_MM).all(),
                    "{what}"
                );

                // A cap for every dart whose mouth is open, pressed towards the centre if
                // it is upright, downwards if it lies across.
                let mouths = sides(piece, &widths).iter().filter(|s| s.chord).count();
                assert_eq!(line.darts.len(), mouths, "{what}: caps");
                for cap in &line.darts {
                    let [first, last] = cap.mouth;
                    let onto = if cap.onto_first { first } else { last };
                    let off = if cap.onto_first { last } else { first };
                    match cap.pressed {
                        Pressed::Centre => assert!(
                            (onto.x - centre).abs() <= (off.x - centre).abs(),
                            "{what}: pressed away from the centre"
                        ),
                        Pressed::Down => assert!(onto.y >= off.y, "{what}: pressed upwards"),
                    }
                    for leg in cap.legs {
                        assert!(distance_to_line(&line.points, leg) < GRID_TOL_MM, "{what}");
                    }
                    assert!(
                        distance_to_line(&line.points, cap.fold[1]) < GRID_TOL_MM,
                        "{what}: the tip of a cap is not on the cutting line"
                    );
                    println!(
                        "{what}: dart at {:.0}, {:.0}: mouth {:.1} mm, {:?}, tip {:.2} mm above \
                         the mouth, legs {:.2} and {:.2} mm",
                        first.x,
                        first.y,
                        first.distance(last),
                        cap.pressed,
                        cap.fold[0].distance(cap.fold[1]),
                        cap.legs[0].distance(first),
                        cap.legs[1].distance(last)
                    );
                }

                // The notches: one mark each; cut from the cutting line, square to the
                // edge, where the edge has a margin.
                let notches = table.notches_of(p);
                notch_marks(piece, &widths, &line, notches, &mut marks);
                assert_eq!(marks.len(), notches.len(), "{what}: marks");
                for mark in &marks {
                    let notch = notches[mark.notch as usize];
                    let edge = notch.edge as usize;
                    let along = (mark.to - mark.from).normalize();
                    assert!(along.dot(notch.dir) < -1.0 + 1e-9, "{what}: not square");
                    let lip = piece.edges[edge].kind == RimKind::Dart;
                    match mark.kind {
                        NotchMarkKind::Snip => {
                            assert!(!lip && widths[edge] > 0.0, "{what}");
                            assert!(distance_to_line(&line.points, mark.from) < 1e-6, "{what}");
                            let depth = mark.from.distance(notch.at);
                            let length = mark.from.distance(mark.to);
                            assert!(length <= NOTCH_LEN_MM + 1e-9 && length < depth, "{what}");
                            worst_depth = worst_depth.max((depth - widths[edge]).abs());
                        }
                        NotchMarkKind::Mark => {
                            let length = mark.from.distance(mark.to);
                            assert!((length - NOTCH_LEN_MM).abs() < 1e-9, "{what}");
                            assert!(lip || widths[edge] == 0.0, "{what}: a notch not cut");
                        }
                    }
                }

                // One margin all round, then a wider one: never a smaller pattern.
                let even = vec![SEAM_MM; widths.len()];
                let (even_line, _) = cut_of(&what, part, &even, &mut ws);
                let wider: Vec<f64> = widths.iter().map(|w| w.max(SEAM_MM) + 5.0).collect();
                let (wider_line, _) = cut_of(&what, part, &wider, &mut ws);
                let slack = 1e-4 * line.points.len() as f64;
                assert!(area(&even_line.points) >= area(&line.points).min(area(&even_line.points)));
                assert!(
                    area(&wider_line.points) >= area(&even_line.points) - slack,
                    "{what}"
                );
                assert!(
                    area(&wider_line.points) >= area(&line.points) - slack,
                    "{what}"
                );
                // No margin: the seam line, with the mouths of the darts closed.
                let none = vec![0.0; widths.len()];
                let (bare, _) = cut_of(&what, part, &none, &mut ws);
                assert!(area(&bare.points) <= area(&line.points) + slack, "{what}");
            }
        }
    }
    println!(
        "cutting lines: up to {most_points} points; away from corners off by {worst_off:.6} mm \
         at most; notches {worst_depth:.6} mm from the margin of their edge at most"
    );
}

/// Draws the two garments at the three sizes, seam lines, cutting lines, notches and the
/// caps of the darts, into `target/margini/`: a sheet for each garment and size, and a
/// close-up of every dart.
///
/// ```text
/// cargo test -p mou-core --release --test allowance_golden pictures -- --ignored
/// ```
#[test]
#[ignore = "writes pictures to look at"]
#[allow(clippy::too_many_lines)]
fn pictures_of_the_cutting_lines() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/margini");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    let mut ws = AllowanceWorkspace::new();
    let path = |points: &[DVec2], by: DVec2| {
        let mut d = String::new();
        for (k, p) in points.iter().enumerate() {
            let p = *p + by;
            write!(
                d,
                "{}{:.3} {:.3} ",
                if k == 0 { "M" } else { "L" },
                p.x,
                p.y
            )
            .expect("text");
        }
        d
    };
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &format!("{garment:?} {size}"));
            let table = seam_table(&parts);
            // The pieces side by side, 40 mm apart; a close-up for each dart.
            let mut body = String::new();
            let mut close = String::new();
            let mut close_count: u32 = 0;
            let mut at = DVec2::splat(40.0);
            let mut tall: f64 = 0.0;
            for (p, part) in parts.iter().enumerate() {
                let piece = &part.outline;
                let widths = sewn(&parts, &table, p);
                let allowances = Allowances {
                    widths: &widths,
                    centre_x: centre_x(&part.mesh, &part.pos, piece),
                    centre: &[],
                };
                let mut line = CutLine::new();
                cut_line(piece, allowances, &mut ws, &mut line).expect("a cutting line");
                let mut marks = Vec::new();
                notch_marks(piece, &widths, &line, table.notches_of(p), &mut marks);
                let by = at - line.bbox[0];
                let mut drawing = String::new();
                writeln!(
                    drawing,
                    "<path d=\"{}Z\" fill=\"#f3efe6\" stroke=\"#111\" stroke-width=\"0.5\"/>",
                    path(&line.points[..line.points.len() - 1], by)
                )
                .expect("text");
                writeln!(
                    drawing,
                    "<path d=\"{}Z\" fill=\"#fff\" stroke=\"#1a4fa0\" stroke-width=\"0.35\" \
                     stroke-dasharray=\"3 1.5\"/>",
                    path(&piece.points[..piece.points.len() - 1], by)
                )
                .expect("text");
                for cap in &line.darts {
                    for (mouth, leg) in cap.mouth.iter().zip(cap.legs) {
                        writeln!(
                            drawing,
                            "<path d=\"{}\" fill=\"none\" stroke=\"#1a4fa0\" \
                             stroke-width=\"0.35\" stroke-dasharray=\"3 1.5\"/>",
                            path(&[*mouth, leg], by)
                        )
                        .expect("text");
                    }
                    writeln!(
                        drawing,
                        "<path d=\"{}\" fill=\"none\" stroke=\"#c22\" stroke-width=\"0.3\" \
                         stroke-dasharray=\"1 1\"/>",
                        path(&cap.fold, by)
                    )
                    .expect("text");
                }
                for mark in &marks {
                    let colour = match mark.kind {
                        NotchMarkKind::Snip => "#111",
                        NotchMarkKind::Mark => "#c22",
                    };
                    writeln!(
                        drawing,
                        "<path d=\"{}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"0.7\"/>",
                        path(&[mark.from, mark.to], by)
                    )
                    .expect("text");
                }
                // The grain, and what each edge is: its letter and its margin.
                writeln!(
                    drawing,
                    "<path d=\"{}\" fill=\"none\" stroke=\"#111\" stroke-width=\"0.4\" \
                     marker-end=\"url(#tip)\"/>",
                    path(&line.grain, by)
                )
                .expect("text");
                for (e, edge) in piece.edges.iter().enumerate() {
                    if edge.kind == RimKind::Dart {
                        continue;
                    }
                    let points = piece.edge_points(e);
                    let mid = points[points.len() / 2];
                    let towards = (piece.label_at - mid).normalize_or_zero();
                    let text = mid + by + 9.0 * towards;
                    let letter = table
                        .label_of(p, e)
                        .map_or_else(String::new, |label| format!("{} ", letters(label)));
                    writeln!(
                        drawing,
                        "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" \
                         font-size=\"6\" text-anchor=\"middle\">{letter}{:.0}</text>",
                        text.x, text.y, widths[e]
                    )
                    .expect("text");
                }
                let label = piece.label_at + by;
                writeln!(
                    drawing,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"9\" \
                     text-anchor=\"middle\">{} {size}</text>",
                    label.x, label.y, part.name
                )
                .expect("text");
                body.push_str(&drawing);
                // The close-ups: 112 × 80 mm around each mouth, two and a half times as large.
                for cap in &line.darts {
                    let middle = 0.5 * (cap.fold[0] + cap.fold[1]) + by;
                    let corner = DVec2::new(10.0 + 290.0 * f64::from(close_count % 2), 10.0)
                        + DVec2::new(0.0, 210.0 * f64::from(close_count / 2));
                    writeln!(
                        close,
                        "<svg x=\"{:.0}\" y=\"{:.0}\" width=\"280\" height=\"200\" \
                         viewBox=\"{:.2} {:.2} 112 80\">{drawing}</svg>\n<rect x=\"{:.0}\" \
                         y=\"{:.0}\" width=\"280\" height=\"200\" fill=\"none\" \
                         stroke=\"#999\"/>",
                        corner.x,
                        corner.y,
                        middle.x - 56.0,
                        middle.y - 40.0,
                        corner.x,
                        corner.y
                    )
                    .expect("text");
                    close_count += 1;
                }
                at.x += line.size().x + 40.0;
                tall = tall.max(line.size().y);
            }
            let marker = "<defs><marker id=\"tip\" viewBox=\"0 0 6 6\" refX=\"5\" refY=\"3\" \
                          markerWidth=\"6\" markerHeight=\"6\" orient=\"auto\"><path d=\"M0 0 \
                          L6 3 L0 6 Z\"/></marker></defs>";
            // Square, so that a viewer that makes a square picture of it shows it whole.
            let side = at.x.max(tall + 80.0);
            let sheet = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" \
                 viewBox=\"0 0 {side:.0} {side:.0}\">{marker}<rect width=\"{side:.0}\" \
                 height=\"{side:.0}\" fill=\"#fff\"/>\n{body}</svg>\n",
                2.0 * side,
                2.0 * side
            );
            let file = dir.join(format!("{}-{size}.svg", garment.dir()));
            std::fs::write(&file, sheet).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            println!("wrote {}", file.display());
            let side = 590.0_f64.max(10.0 + 210.0 * f64::from(close_count.div_ceil(2)));
            let sheet = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" \
                 viewBox=\"0 0 {side:.0} {side:.0}\">{marker}<rect width=\"{side:.0}\" \
                 height=\"{side:.0}\" fill=\"#fff\"/>\n{close}</svg>\n",
                2.0 * side,
                2.0 * side
            );
            let file = dir.join(format!("{}-{size}-pince.svg", garment.dir()));
            std::fs::write(&file, sheet).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            println!("wrote {}", file.display());
        }
    }
}
