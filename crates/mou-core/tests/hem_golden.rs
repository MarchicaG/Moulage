//! The lengthened hems of the reference garments (M2-T23): skirt and bodice of
//! `tests/golden/` at the sizes 38, 44 and 54.
//!
//! The skirt is traced on the body and ends at the hips; lengthened by 400 and by 600 mm
//! it is a skirt. The bodice ends at the waist, where its darts open; it is lengthened by
//! 50 mm. Only what holds whatever the lines of the garments are exactly: every piece has a
//! hem along the lowest line of the garment and is lengthened without touching itself; the
//! edges that arrive at the hem are longer by exactly the drop, so the two sides of every
//! seam differ by what they differed before, less than 0.1 mm, and front and back meet at
//! the same height when they are sewn; the lips of the darts on the hem stay as long as
//! each other; the seams and their letters are the same; no notch moves, and the new
//! stretch of a seam has its own every 100 mm; every piece has a cutting line with the
//! margins of a garment that is sewn (seams 10, hem 30, centre on the fold), and the margin
//! of its hem, turned up about the hem, lies on the garment: its two ends fall on the
//! cutting line of the edges that arrive at the hem, to 0.5 mm; no drop is the same piece
//! bit for bit. The numbers are printed, not pinned.
//!
//! The test that is ignored writes the pictures to look at, in `target/orlo/`.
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

use allowance_common::{check, distance_to_line};
use glam::{DVec2, DVec3};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, NotchMarkKind, centre_x, cut_line,
    notch_marks,
};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::hem::{
    HEM_REACH_MAX, HEM_ROUND_MM, HemDrop, HemError, HemWorkspace, contact_of, drop_hem, free_edges,
    hem_edges, prolonged_mm,
};
use mou_pattern::outline::{Contact, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{
    NO_NOTCH, NOTCH_SPACING_MM, NotchKind, SeamInput, SeamKind, SeamTable, letters, seams,
};

/// The two sides of a seam, the two lips of a dart, and the two notches of a pair, on the
/// printed outline: mm (the criterion of the task).
const SIDES_MM: f64 = 0.1;

/// A notch that was there before the hem was lengthened is where it was to this, mm.
const NOTCH_STAYS_MM: f64 = 0.01;

/// The margins of the garments as they would be sewn, mm.
const SEAM_MM: f64 = 10.0;
const HEM_MM: f64 = 30.0;

/// Turned up about the hem, the ends of its margin are on the cutting line of the edges
/// that arrive at the hem to this, mm. On a hem that is straight where it ends it is the
/// grid of the cutting line; a hem that curves there is turned up about a line that is
/// not straight, and the margin is a little short or long of the garment.
const HEM_FOLD_MM: f64 = 0.5;

/// How far each garment is lengthened, mm.
fn drops(garment: Garment) -> &'static [f64] {
    match garment {
        Garment::Skirt => &[400.0, 600.0],
        Garment::Bodice => &[50.0],
    }
}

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

/// The seams of the garment, with `outlines` as the outlines of its pieces.
fn seam_table(parts: &[Part], outlines: &[PatternPiece]) -> SeamTable {
    let inputs: Vec<SeamInput<'_>> = parts
        .iter()
        .zip(outlines)
        .map(|(part, outline)| SeamInput {
            id: part.id,
            region: part.region,
            mesh: &part.mesh,
            outline,
            base: &part.outline,
            centre: &[],
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    table
}

/// Per piece, which edges have nothing sewn to them: as the scene will say, from the
/// regions that are pieces.
fn free_of(parts: &[Part]) -> Vec<Vec<bool>> {
    let regions: Vec<u32> = parts.iter().map(|part| part.region).collect();
    parts
        .iter()
        .map(|part| {
            let mut free = Vec::new();
            free_edges(&part.outline, &regions, &mut free);
            free
        })
        .collect()
}

/// The line of the hem of the garment: the one the lowest hem of its first piece runs
/// along.
fn hem_line(parts: &[Part], free: &[Vec<bool>]) -> u32 {
    let piece = &parts[0].outline;
    let mut hems = Vec::new();
    hem_edges(piece, &free[0], &mut hems);
    let lowest = |e: usize| {
        let points = piece.edge_points(e);
        points.iter().map(|p| p.y).sum::<f64>() / points.len() as f64
    };
    (0..piece.edges.len())
        .filter(|&e| hems[e])
        .max_by(|&a, &b| lowest(a).total_cmp(&lowest(b)))
        .map(|e| piece.edges[e].curve)
        .expect("a hem on the first piece")
}

/// The outlines of the garment with the hems along `curve` dropped by `mm`.
fn lengthened(
    what: &str,
    parts: &[Part],
    free: &[Vec<bool>],
    curve: u32,
    mm: f64,
    ws: &mut HemWorkspace,
) -> (Vec<PatternPiece>, Vec<HemDrop>) {
    parts
        .iter()
        .zip(free)
        .map(|(part, free)| {
            let mut long = part.outline.clone();
            let done = drop_hem(&mut long, free, curve, mm, ws)
                .unwrap_or_else(|e| panic!("{what} {} by {mm}: {e}", part.name));
            // The same bytes from a new workspace.
            let mut again = part.outline.clone();
            drop_hem(&mut again, free, curve, mm, &mut HemWorkspace::new()).expect("again");
            assert_eq!(again, long, "{what} {}: not the same twice", part.name);
            (long, done)
        })
        .unzip()
}

/// The margins of piece `p` as it would be sewn: 30 mm on the hems along `curve`, none on
/// the free edge that runs up and down nearest to the centre of the body (the centre, cut
/// on the fold) and on the lips, 10 mm on everything else.
fn sewn(part: &Part, piece: &PatternPiece, free: &[bool], curve: u32) -> Vec<f64> {
    let centre = centre_x(&part.mesh, &part.pos, piece);
    let mut hems = Vec::new();
    hem_edges(piece, free, &mut hems);
    let upright = |e: usize| {
        let points = piece.edge_points(e);
        let span = points[points.len() - 1] - points[0];
        span.x.abs() < span.y.abs()
    };
    let mean = |e: usize| {
        let points = piece.edge_points(e);
        points.iter().sum::<DVec2>() / points.len() as f64
    };
    let fold = (0..piece.edges.len())
        .filter(|&e| free[e] && upright(e))
        .min_by(|&a, &b| {
            (mean(a).x - centre)
                .abs()
                .total_cmp(&(mean(b).x - centre).abs())
        });
    (0..piece.edges.len())
        .map(|e| {
            if piece.edges[e].kind == RimKind::Dart || Some(e) == fold {
                0.0
            } else if hems[e] && piece.edges[e].curve == curve {
                HEM_MM
            } else {
                SEAM_MM
            }
        })
        .collect()
}

/// Turns up the margin of every hem of `piece` (`hems`, with the margins `widths`) cut along
/// `line`, at each end where an edge that is not a hem arrives: every point of the cutting
/// line that is inside the depth of the margin beside that end, and is not on the lower
/// edge of the margin, is mirrored about the hem (the line of its segment at that end).
/// Returns how many ends were turned and how far from the cutting line, at most, a
/// mirrored point is, mm.
fn turned_up(piece: &PatternPiece, hems: &[bool], widths: &[f64], line: &CutLine) -> (usize, f64) {
    let count = piece.edges.len();
    let (mut ends, mut worst) = (0, 0.0_f64);
    for e in (0..count).filter(|&e| hems[e] && widths[e] > 0.0) {
        let points = piece.edge_points(e);
        let last = points.len() - 1;
        for (corner, inner, next) in [
            (points[0], points[1], (e + count - 1) % count),
            (points[last], points[last - 1], (e + 1) % count),
        ] {
            if hems[next] || piece.edges[next].kind == RimKind::Dart {
                continue;
            }
            let beyond = (corner - inner).normalize();
            // Away from the piece: the hem runs towards +x.
            let down = if beyond.x > 0.0 {
                DVec2::new(-beyond.y, beyond.x)
            } else {
                DVec2::new(beyond.y, -beyond.x)
            };
            let depth = widths[e];
            let reach = 2.0 * widths[next] + depth + 1.0;
            let mut turned = 0;
            for w in line.points.windows(2) {
                for k in 0..32 {
                    let p = w[0].lerp(w[1], f64::from(k) / 32.0);
                    let (below, beside) = ((p - corner).dot(down), (p - corner).dot(beyond));
                    // Not the lower edge of the margin of the hem, which follows the hem.
                    let lower = distance_to_line(points, p) > depth - 0.05;
                    if beside.abs() > reach || below < 0.05 || below > depth - 0.05 || lower {
                        continue;
                    }
                    let folded = p - 2.0 * below * down;
                    worst = worst.max(distance_to_line(&line.points, folded));
                    turned += 1;
                }
            }
            assert!(turned > 0, "nothing to turn up at an end of edge {e}");
            ends += 1;
        }
    }
    (ends, worst)
}

/// The angle to the grain, degrees, of the prolongation at end `end` of edge `e`.
fn slant(piece: &PatternPiece, e: usize, end: usize) -> f64 {
    let points = piece.edge_points(e);
    let d = if end == 0 {
        points[0] - points[1]
    } else {
        points[points.len() - 1] - points[points.len() - 2]
    };
    d.x.atan2(d.y).to_degrees()
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_reference_garments_can_be_lengthened() {
    let mut ws = HemWorkspace::new();
    let mut cut_ws = AllowanceWorkspace::new();
    let mut marks: Vec<NotchMark> = Vec::new();
    let mut worst_sides: f64 = 0.0;
    let mut worst_change: f64 = 0.0;
    let mut worst_notch: f64 = 0.0;
    let mut worst_pair: f64 = 0.0;
    let mut worst_fold: f64 = 0.0;
    let mut worst_level: f64 = 0.0;
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &what);
            let free = free_of(&parts);
            let curve = hem_line(&parts, &free);
            let outlines: Vec<PatternPiece> = parts.iter().map(|p| p.outline.clone()).collect();
            let base = seam_table(&parts, &outlines);

            // What the outline says of itself, worked out again.
            for part in &parts {
                assert_eq!(
                    contact_of(&part.outline, &mut ws),
                    part.outline.contact,
                    "{what} {}",
                    part.name
                );
            }
            // No drop: the same pieces, bit for bit.
            let (same, done) = lengthened(&what, &parts, &free, curve, 0.0, &mut ws);
            assert_eq!(same, outlines, "{what}: no drop");
            assert!(done.iter().all(HemDrop::is_none), "{what}");
            // A line that is sewn, or that no piece is on: nothing.
            for seam in &base.seams {
                if seam.kind == SeamKind::Join && seam.curve != curve {
                    let (same, _) = lengthened(&what, &parts, &free, seam.curve, 400.0, &mut ws);
                    assert_eq!(same, outlines, "{what}: a sewn line");
                }
            }

            // As far as the tool on the table goes, in its steps of 5 mm: a piece is
            // lengthened, or refused and left as it was.
            for (part, free) in parts.iter().zip(&free) {
                let mut refused = None;
                let mut mm = 5.0;
                while mm <= 1500.0 {
                    let mut long = part.outline.clone();
                    match drop_hem(&mut long, free, curve, mm, &mut ws) {
                        Ok(done) => {
                            assert!(done.hems > 0, "{what} {}", part.name);
                            assert_ne!(long.contact, Contact::Crossing, "{what} {}", part.name);
                        }
                        Err(error) => {
                            assert_eq!(error, HemError::Crossing, "{what} {}", part.name);
                            assert_eq!(long, part.outline, "{what} {}: touched", part.name);
                            refused.get_or_insert(mm);
                        }
                    }
                    mm += 5.0;
                }
                println!(
                    "{what} {}: first drop refused {refused:?} mm (the edges that arrive at \
                     the hem meet)",
                    part.name
                );
                if garment == Garment::Skirt {
                    assert_eq!(refused, None, "{what} {}", part.name);
                }
            }

            for &mm in drops(garment) {
                let what = format!("{what} +{mm}");
                let (long, done) = lengthened(&what, &parts, &free, curve, mm, &mut ws);
                let table = seam_table(&parts, &long);

                // Every piece has the hem, and is still an outline.
                for (p, part) in parts.iter().enumerate() {
                    let (was, is) = (&part.outline, &long[p]);
                    let what = format!("{what} {}", part.name);
                    assert!(done[p].hems > 0, "{what}: no hem along line {curve}");
                    assert_eq!(done[p].lone_lips, 0, "{what}");
                    assert_ne!(is.contact, Contact::Crossing, "{what}");
                    assert_eq!(contact_of(is, &mut ws), is.contact, "{what}");
                    assert_eq!(is.edges.len(), was.edges.len(), "{what}");
                    assert_eq!(is.points.first(), is.points.last(), "{what}");
                    let mut hems = Vec::new();
                    hem_edges(was, &free[p], &mut hems);
                    let mut slants = String::new();
                    for (e, (edge, old)) in is.edges.iter().zip(&was.edges).enumerate() {
                        let length: f64 = is
                            .edge_points(e)
                            .windows(2)
                            .map(|w| w[0].distance(w[1]))
                            .sum();
                        assert!((length - edge.len_mm).abs() < 1e-9, "{what}: edge {e}");
                        let ends = prolonged_mm(is, e);
                        let grew = edge.len_mm - old.len_mm;
                        if hems[e] && edge.curve == curve {
                            assert_eq!(ends, [0.0; 2], "{what}: hem {e}");
                            // Every point of the hem went down: its two ends by the drop,
                            // the others as far as the level of the new hem, which is at the
                            // drop from the old one (M3-T30c; `hem_level.rs` reads the level).
                            // The new hem has points the old one had not, where its
                            // chords would leave the level (M3-T30f).
                            let (old, new) = (was.edge_points(e), is.edge_points(e));
                            assert!(new.len() >= old.len(), "{what}: hem {e}");
                            for k in [0, old.len() - 1] {
                                let by = new[if k == 0 { 0 } else { new.len() - 1 }] - old[k];
                                assert!((by.length() - mm).abs() < 1e-9, "{what}: hem {e}");
                                assert!(by.y > 0.5 * mm, "{what}: hem {e} moved by {by}");
                            }
                            for b in new {
                                let by = distance_to_line(old, *b);
                                assert!(
                                    by <= HEM_REACH_MAX * mm + 1e-9,
                                    "{what}: hem {e} moved by {by}"
                                );
                                // From the hems of the line as they were.
                                let level = (0..was.edges.len())
                                    .filter(|&h| hems[h] && was.edges[h].curve == curve)
                                    .map(|h| distance_to_line(was.edge_points(h), *b))
                                    .fold(f64::INFINITY, f64::min);
                                // Beyond it only where a hollow of the level is rounded
                                // (M3 review D, M1).
                                assert!(
                                    level < mm + HEM_ROUND_MM + 1e-5,
                                    "{what}: hem {e} at {level}"
                                );
                                worst_level = worst_level.max(mm - level);
                            }
                        } else {
                            // Longer by the drop for each end that arrives at the hem.
                            let count = ends.iter().filter(|&&end| end > 0.0).count();
                            assert!(
                                (grew - count as f64 * mm).abs() < 1e-9,
                                "{what}: edge {e} grew by {grew}"
                            );
                            for (k, end) in ends.into_iter().enumerate() {
                                if end > 0.0 {
                                    assert!((end - mm).abs() < 1e-9, "{what}: edge {e}");
                                    write!(slants, " {e}:{:+.1}", slant(is, e, k)).expect("text");
                                }
                            }
                        }
                    }
                    let rise = |piece: &PatternPiece| {
                        let ys = (0..piece.edges.len())
                            .filter(|&e| hems[e] && piece.edges[e].curve == curve)
                            .flat_map(|e| piece.edge_points(e).iter().map(|p| p.y));
                        let (low, high) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |m, y| {
                            (m.0.min(y), m.1.max(y))
                        });
                        high - low
                    };
                    println!(
                        "{what}: {:?}; prolongations at (edge:degrees from the grain){slants}; \
                         the hem spans {:.1} mm of height, {:.1} before; {} -> {} points, box \
                         {:.0} x {:.0} -> {:.0} x {:.0}",
                        done[p],
                        rise(is),
                        rise(was),
                        was.points.len() - 1,
                        is.points.len() - 1,
                        was.size().x,
                        was.size().y,
                        is.size().x,
                        is.size().y
                    );

                    // A cutting line, with the margins of a garment that is sewn.
                    let widths = sewn(part, is, &free[p], curve);
                    assert!(widths.contains(&HEM_MM), "{what}: {widths:?}");
                    let allowances = Allowances {
                        widths: &widths,
                        centre_x: centre_x(&part.mesh, &part.pos, is),
                        centre: &[],
                    };
                    let mut line = CutLine::new();
                    assert_eq!(
                        cut_line(is, allowances, &mut cut_ws, &mut line),
                        Ok(()),
                        "{what}: margins {widths:?}"
                    );
                    check(&what, is, &widths, &line);
                    // Turned up, the margin of the hem lies on the garment.
                    let mut hems = Vec::new();
                    hem_edges(is, &free[p], &mut hems);
                    let (ends, off) = turned_up(is, &hems, &widths, &line);
                    println!("{what}: the hem turned up at {ends} ends, {off:.4} mm off at most");
                    assert!(ends >= 2, "{what}: {ends} ends of the hem");
                    assert!(
                        off < HEM_FOLD_MM,
                        "{what}: turned up, the hem is {off} mm off"
                    );
                    worst_fold = worst_fold.max(off);
                    let notches = table.notches_of(p);
                    notch_marks(is, &widths, &line, notches, &mut marks);
                    assert_eq!(marks.len(), notches.len(), "{what}: marks");
                }

                // The same seams with the same letters; each as much longer on both sides.
                assert_eq!(table.seams.len(), base.seams.len(), "{what}");
                for (seam, old) in table.seams.iter().zip(&base.seams) {
                    let letter = letters(seam.label);
                    assert_eq!(
                        (seam.arc, seam.kind, seam.sides, seam.label),
                        (old.arc, old.kind, old.sides, old.label),
                        "{what}: seam {letter}"
                    );
                    let change = seam.diff_mm() - old.diff_mm();
                    assert!(
                        change.abs() < 1e-9,
                        "{what}: seam {letter} differs by {change} more"
                    );
                    assert!(
                        seam.diff_mm().abs() < SIDES_MM,
                        "{what}: seam {letter}: {:?}",
                        seam.len_mm
                    );
                    worst_change = worst_change.max(change.abs());
                    worst_sides = worst_sides.max(seam.diff_mm().abs());
                    let grew = seam.len_mm[0] - old.len_mm[0];
                    if grew > 0.0 {
                        println!(
                            "{what}: seam {letter} ({:?}) {:.3} / {:.3} -> {:.3} / {:.3} mm, \
                             sides differ by {:+.4} mm",
                            seam.kind,
                            old.len_mm[0],
                            old.len_mm[1],
                            seam.len_mm[0],
                            seam.len_mm[1],
                            seam.diff_mm()
                        );
                    }
                }
                // Front and back meet at the same height: what one sews in one go, from
                // the waist to the new hem, is as long on both.
                let mut longer = 0;
                for (run, old) in table.runs.iter().zip(&base.runs) {
                    assert!(run.diff_mm().abs() < SIDES_MM, "{what}: {:?}", run.len_mm);
                    let grew = [run.len_mm[0] - old.len_mm[0], run.len_mm[1] - old.len_mm[1]];
                    if grew[0] > 0.0 {
                        longer += 1;
                        assert!((grew[0] - mm).abs() < 1e-9 && (grew[1] - mm).abs() < 1e-9);
                    }
                }
                assert!(longer > 0, "{what}: no seam arrives at the hem");

                // No notch has moved.
                for old in &base.notches {
                    let near = table
                        .notches
                        .iter()
                        .filter(|n| (n.piece, n.edge, n.kind) == (old.piece, old.edge, old.kind))
                        .map(|n| n.at.distance(old.at))
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        near < NOTCH_STAYS_MM,
                        "{what}: the notch at {} of piece {} is {near} mm away",
                        old.at,
                        old.piece
                    );
                    worst_notch = worst_notch.max(near);
                }
                // The pairs still go together, and the new stretches have their own: along
                // a seam the notches are a whole number of spacings apart.
                for (i, notch) in table.notches.iter().enumerate() {
                    // A centre sewn to the mirrored copy has its notches once (M3-T14).
                    let twin = table.seams[notch.seam as usize].sides[1].twin;
                    if notch.kind != NotchKind::Along || twin {
                        continue;
                    }
                    assert_ne!(notch.mate, NO_NOTCH, "{what}");
                    let mate = table.notches[notch.mate as usize];
                    assert_eq!(mate.mate as usize, i, "{what}");
                    let apart = (notch.from_start_mm - mate.from_start_mm).abs();
                    assert!(apart < SIDES_MM, "{what}: a pair {apart} mm apart");
                    worst_pair = worst_pair.max(apart);
                }
                for (s, seam) in table.seams.iter().enumerate() {
                    let side = seam.sides[0];
                    let along: Vec<f64> = table
                        .notches_of(side.piece as usize)
                        .iter()
                        .filter(|n| {
                            n.seam as usize == s
                                && n.edge == side.edge
                                && n.kind == NotchKind::Along
                        })
                        .map(|n| n.from_start_mm)
                        .collect();
                    let before = base
                        .notches_of(side.piece as usize)
                        .iter()
                        .filter(|n| {
                            n.seam as usize == s
                                && n.edge == side.edge
                                && n.kind == NotchKind::Along
                        })
                        .count();
                    assert!(along.len() >= before, "{what}");
                    let grew = seam.len_mm[0] - base.seams[s].len_mm[0];
                    if grew >= 2.0 * NOTCH_SPACING_MM {
                        // At least one for each 100 mm added, a corner apart.
                        let fresh = along.len() - before;
                        assert!(
                            (fresh + 1) as f64 >= (grew / NOTCH_SPACING_MM).floor(),
                            "{what}: seam {}: {fresh} new notches on {grew} mm",
                            letters(seam.label)
                        );
                    }
                    for pair in along.windows(2) {
                        let steps = (pair[1] - pair[0]) / NOTCH_SPACING_MM;
                        assert!(
                            (steps - steps.round()).abs() < 1e-3 && steps > 0.5,
                            "{what}: notches {along:?}"
                        );
                    }
                    if grew > 0.0 {
                        println!(
                            "{what}: seam {} notches {before} -> {} at {along:.1?}",
                            letters(seam.label),
                            along.len()
                        );
                    }
                }
            }
        }
    }
    println!(
        "lengthened: sides of a seam {worst_sides:.4} mm apart at most, {worst_change:.1e} mm \
         more than before; old notches moved by {worst_notch:.5} mm at most; pairs \
         {worst_pair:.4} mm apart at most; turned up, the margin of a hem is \
         {worst_fold:.4} mm off the garment at most; a point of a hem is {worst_level:.3} mm \
         short of the level at most (at an end where a neighbour leans over the hem, or a dart \
         opens)"
    );
}

/// Draws the skirt of size 44 as it is, lengthened by 400 and by 600 mm, and the bodice as
/// it is and lengthened by 50 mm, with seam lines, cutting lines, notches and letters,
/// into `target/orlo/`.
///
/// ```text
/// cargo test -p mou-core --release --test hem_golden pictures -- --ignored
/// ```
#[test]
#[ignore = "writes pictures to look at"]
#[allow(clippy::too_many_lines)]
fn pictures_of_the_lengthened_hems() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/orlo");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    let mut ws = HemWorkspace::new();
    let mut cut_ws = AllowanceWorkspace::new();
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
        let size = GOLDEN_SIZE;
        let engine = garment_at(garment, size);
        let parts = parts_of(&engine, &format!("{garment:?} {size}"));
        let free = free_of(&parts);
        let curve = hem_line(&parts, &free);
        let mut body = String::new();
        let mut at = DVec2::splat(40.0);
        let mut tall: f64 = 0.0;
        for mm in std::iter::once(0.0).chain(drops(garment).iter().copied()) {
            let (long, _) = lengthened("picture", &parts, &free, curve, mm, &mut ws);
            let table = seam_table(&parts, &long);
            for (p, part) in parts.iter().enumerate() {
                let piece = &long[p];
                let widths = sewn(part, piece, &free[p], curve);
                let allowances = Allowances {
                    widths: &widths,
                    centre_x: centre_x(&part.mesh, &part.pos, piece),
                    centre: &[],
                };
                let mut line = CutLine::new();
                cut_line(piece, allowances, &mut cut_ws, &mut line).expect("a cutting line");
                let mut marks = Vec::new();
                notch_marks(piece, &widths, &line, table.notches_of(p), &mut marks);
                let by = at - line.bbox[0];
                writeln!(
                    body,
                    "<path d=\"{}Z\" fill=\"#f3efe6\" stroke=\"#111\" stroke-width=\"0.7\"/>",
                    path(&line.points[..line.points.len() - 1], by)
                )
                .expect("text");
                writeln!(
                    body,
                    "<path d=\"{}Z\" fill=\"#fff\" stroke=\"#1a4fa0\" stroke-width=\"0.5\" \
                     stroke-dasharray=\"4 2\"/>",
                    path(&piece.points[..piece.points.len() - 1], by)
                )
                .expect("text");
                // What the piece was before the hem was lengthened.
                if mm > 0.0 {
                    writeln!(
                        body,
                        "<path d=\"{}Z\" fill=\"none\" stroke=\"#2a8\" stroke-width=\"0.4\"/>",
                        path(&part.outline.points[..part.outline.points.len() - 1], by)
                    )
                    .expect("text");
                }
                for cap in &line.darts {
                    for (mouth, leg) in cap.mouth.iter().zip(cap.legs) {
                        writeln!(
                            body,
                            "<path d=\"{}\" fill=\"none\" stroke=\"#1a4fa0\" \
                             stroke-width=\"0.5\" stroke-dasharray=\"4 2\"/>",
                            path(&[*mouth, leg], by)
                        )
                        .expect("text");
                    }
                }
                for mark in &marks {
                    let colour = match mark.kind {
                        NotchMarkKind::Snip => "#c22",
                        NotchMarkKind::Mark => "#e80",
                    };
                    let notch = table.notches_of(p)[mark.notch as usize];
                    let tip = notch.at - 6.0 * notch.dir;
                    writeln!(
                        body,
                        "<path d=\"{}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.6\"/>",
                        path(&[mark.from, tip], by)
                    )
                    .expect("text");
                }
                writeln!(
                    body,
                    "<path d=\"{}\" fill=\"none\" stroke=\"#111\" stroke-width=\"0.6\"/>",
                    path(&piece.grain, by)
                )
                .expect("text");
                for (e, edge) in piece.edges.iter().enumerate() {
                    if edge.kind == RimKind::Dart {
                        continue;
                    }
                    let points = piece.edge_points(e);
                    let mid = 0.5 * (points[points.len() / 2] + points[(points.len() - 1) / 2]);
                    let towards = (piece.label_at - mid).normalize_or_zero();
                    let text = mid + by + 16.0 * towards;
                    let letter = table
                        .label_of(p, e)
                        .map_or_else(String::new, |label| format!("{} ", letters(label)));
                    writeln!(
                        body,
                        "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" \
                         font-size=\"11\" text-anchor=\"middle\">{letter}{:.0} mm</text>",
                        text.x, text.y, edge.len_mm
                    )
                    .expect("text");
                }
                let label = piece.label_at + by;
                writeln!(
                    body,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"14\" \
                     text-anchor=\"middle\">{} {size} +{mm:.0}</text>",
                    label.x, label.y, part.name
                )
                .expect("text");
                at.x += line.size().x + 40.0;
                tall = tall.max(line.size().y);
            }
            at.x += 60.0;
        }
        // Square, so that a viewer that makes a square picture of it shows it whole.
        let sheet_mm = at.x.max(tall + 80.0);
        let sheet = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sheet_mm:.0}\" height=\"{sheet_mm:.0}\" \
             viewBox=\"0 0 {sheet_mm:.0} {sheet_mm:.0}\"><rect width=\"{sheet_mm:.0}\" height=\"{sheet_mm:.0}\" \
             fill=\"#ddd\"/>{body}</svg>"
        );
        let file = dir.join(format!("{}-{size}.svg", garment.dir()));
        std::fs::write(&file, sheet).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        println!("{}", file.display());
    }
}
