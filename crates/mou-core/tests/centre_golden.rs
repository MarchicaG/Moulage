//! The centre of the reference garments (M3-T14, D49): skirt and bodice of `tests/golden/`
//! at the sizes 38, 44 and 54, which are half garments whose centre front and centre back
//! are free edges along the reference lines of the body, with those edges said to be on the
//! fold, sewn to the mirrored copy of the piece, or left open.
//!
//! Only what holds whatever the lines of the garments are exactly (they are being worked on,
//! and so is the flattening): no number of a pattern is pinned here.
//!
//! - **On the fold** (the pieces flattened with their centre kept straight, as the scene
//!   will): the fold is an upright line, to the bit, with the piece on one side; the other
//!   half and the piece make one simple polygon of twice the area; no seam and no notch on
//!   the fold, and the table of the seams is the one of the garment without a centre; the
//!   cutting line has nothing beyond the fold and its points there are on it exactly; opened
//!   along the fold it is the cutting line of the whole piece, built as an outline of its own
//!   (so the margins of the hem, of the waist and of the neck arrive at the fold as they
//!   would on a piece that was never folded); a hem lengthened next to the fold leaves the
//!   fold straight and longer by as much.
//! - **Sewn**: one seam more for each piece, the piece with its copy, its two sides equal to
//!   the bit, with its letter after those of the pieces before it; the letters that are
//!   there stay when a piece is added; its notches are on the piece once, cut into a margin
//!   that is the one of any seam.
//! - **Open**: nothing changes: a free edge with its margin.
//!
//! The test that is ignored writes the pictures to look at, in `target/piega/`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[path = "../../mou-pattern/tests/allowance_common/mod.rs"]
mod allowance_common;

use std::fmt::Write as _;

use allowance_common::{area, check, distance_to_line, is_simple, open_tol};
use glam::{DVec2, DVec3};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, NotchMarkKind, cut_line, notch_marks,
};
use mou_pattern::flatten::{FlatShape, FlattenJob};
use mou_pattern::hem::{HemWorkspace, drop_hem, free_edges, hem_edges, prolonged_mm};
use mou_pattern::outline::{
    CentreKind, FoldLine, OutlineWorkspace, PatternEdge, PatternPiece, fold_line, outline, unfolded,
};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{
    NO_NOTCH, NOTCH_CLEARANCE_MM, NOTCH_SPACING_MM, NotchKind, SeamInput, SeamKind, SeamTable,
    letters, seams,
};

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
    /// The edges that run along the centre of the body.
    centre: Vec<u32>,
    outline: PatternPiece,
}

impl Part {
    /// What its edges are along the centre, if the centre is `kind`.
    fn kinds(&self, kind: CentreKind) -> Vec<Option<CentreKind>> {
        (0..self.mesh.rim_arcs.len() as u32)
            .map(|e| self.centre.contains(&e).then_some(kind))
            .collect()
    }
}

/// The pieces of the document in the order of their ids; with `straight`, flattened with
/// their centre kept on a line, as a piece on the fold is.
fn parts_of(engine: &Engine, what: &str, straight: bool) -> Vec<Part> {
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
            // Every vertex within a millimetre of the plane of symmetry: the reference
            // lines of the centre front and of the centre back.
            let centre: Vec<u32> = (0..mesh.rim_arcs.len())
                .filter(|&arc| {
                    mesh.arc_vertices(arc)
                        .all(|v| pos[v as usize].x.abs() < 1.0)
                })
                .map(|arc| arc as u32)
                .collect();
            assert_eq!(
                centre.len(),
                1,
                "{what} {}: one edge on the centre",
                piece.name
            );
            let shape = FlatShape {
                straight: if straight { &centre } else { &[] },
            };
            assert_eq!(
                job.start_shaped(&mesh, &pos, None, shape),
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
                centre,
                outline: printed,
            }
        })
        .collect()
}

/// The table of the seams of `parts`, printed as `outlines`, with the centre of each as
/// `kinds` say.
fn seam_table(
    parts: &[Part],
    outlines: &[&PatternPiece],
    kinds: &[Vec<Option<CentreKind>>],
) -> SeamTable {
    let inputs: Vec<SeamInput<'_>> = parts
        .iter()
        .zip(outlines)
        .zip(kinds)
        .map(|((part, outline), centre)| SeamInput {
            id: part.id,
            region: part.region,
            mesh: &part.mesh,
            outline,
            base: &part.outline,
            centre,
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    table
}

/// Which edges of each piece have nothing sewn to them, from the regions that are pieces.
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

/// The margins of `piece` as it would be sewn: 30 mm on its hems, none on the lips of its
/// darts, 10 mm on everything else, the centre too (on the fold it is not read).
fn sewn(piece: &PatternPiece, base: &PatternPiece, free: &[bool]) -> Vec<f64> {
    let mut hems = Vec::new();
    hem_edges(base, free, &mut hems);
    (0..piece.edges.len())
        .map(|e| {
            if piece.edges[e].kind == RimKind::Dart {
                0.0
            } else if hems[e] {
                HEM_MM
            } else {
                SEAM_MM
            }
        })
        .collect()
}

fn cut_of(
    what: &str,
    piece: &PatternPiece,
    widths: &[f64],
    centre_x: f64,
    centre: &[Option<CentreKind>],
    ws: &mut AllowanceWorkspace,
) -> CutLine {
    let allowances = Allowances {
        widths,
        centre_x,
        centre,
    };
    let mut line = CutLine::new();
    cut_line(piece, allowances, &mut AllowanceWorkspace::new(), &mut line)
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    // The same bytes from a workspace that has made others.
    let mut again = CutLine::new();
    assert_eq!(
        cut_line(piece, allowances, ws, &mut again),
        Ok(()),
        "{what}"
    );
    assert_eq!(again, line, "{what}: not the same from a used workspace");
    line
}

/// The whole piece as an outline of its own: `piece` from the end of its fold round to the
/// start, then its mirror image back, edge for edge, with the widths of both. For a piece
/// whose fold is one edge.
fn whole_of(piece: &PatternPiece, fold: &FoldLine, widths: &[f64]) -> (PatternPiece, Vec<f64>) {
    assert_eq!(fold.edges[0], fold.edges[1], "one edge on the fold");
    let count = piece.edges.len();
    let on_fold = fold.edges[0] as usize;
    let rest: Vec<usize> = (1..count).map(|k| (on_fold + k) % count).collect();
    // The half, from the end of the fold to its start.
    let mut points: Vec<DVec2> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for &e in &rest {
        let line = piece.edge_points(e);
        let start = points.len().saturating_sub(1);
        if points.is_empty() {
            points.push(line[0]);
        }
        assert_eq!(points[start], line[0], "the edges follow each other");
        points.extend_from_slice(&line[1..]);
        spans.push((start, points.len() - 1));
    }
    let steps = points.len() - 1;
    assert_eq!([points[steps], points[0]], fold.ends);
    // Its image, back from the start of the fold to its end.
    for i in (1..steps).rev() {
        points.push(fold.mirror(points[i]));
    }
    points.push(points[0]);
    let edge = |e: usize, (start, end): (usize, usize), image: bool| {
        let was = &piece.edges[e];
        let line = if image {
            (2 * steps - end) as u32..(2 * steps - start + 1) as u32
        } else {
            start as u32..end as u32 + 1
        };
        PatternEdge {
            // The lips of the image are a dart of their own.
            arc: if image { was.arc ^ (1 << 30) } else { was.arc },
            curve: was.curve,
            kind: was.kind,
            line,
            len_mm: was.len_mm,
        }
    };
    let mut edges: Vec<PatternEdge> = rest
        .iter()
        .zip(&spans)
        .map(|(&e, &span)| edge(e, span, false))
        .collect();
    edges.extend(
        rest.iter()
            .zip(&spans)
            .rev()
            .map(|(&e, &span)| edge(e, span, true)),
    );
    let mut wide: Vec<f64> = rest.iter().map(|&e| widths[e]).collect();
    wide.extend(rest.iter().rev().map(|&e| widths[e]));
    // The welded mouths: a point of the half is a point of the whole where the outline
    // says the same point is.
    let ring = piece.points.len() - 1;
    let from = fold.at[1] as usize;
    let place = |q: u32| (q as usize + ring - from) % ring;
    let mut welds: Vec<[u32; 2]> = Vec::new();
    for &[a, b] in &piece.welds {
        let (a, b) = (place(a), place(b));
        assert!(a <= steps && b <= steps && points[a] == points[b]);
        welds.push([a.min(b) as u32, a.max(b) as u32]);
        let (a, b) = (2 * steps - a, 2 * steps - b);
        welds.push([a.min(b) as u32, a.max(b) as u32]);
    }
    welds.sort_unstable();
    let low = points.iter().copied().reduce(DVec2::min).expect("points");
    let high = points.iter().copied().reduce(DVec2::max).expect("points");
    let whole = PatternPiece {
        rim_at: (0..points.len() as u32).collect(),
        points,
        edges,
        bbox: [low, high],
        grain: piece.grain,
        label_at: piece.label_at,
        label_room_mm: piece.label_room_mm,
        contact: piece.contact,
        welds,
    };
    (whole, wide)
}

/// Checks the cutting line `cut` of `piece`, which is on the fold, with the margins
/// `widths`: nothing beyond the fold, the stretch on the fold, and that opened along the
/// fold it is the cutting line of the whole piece. Returns how far it is from it, mm.
fn opened(
    what: &str,
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
    widths: &[f64],
    cut: &CutLine,
    ws: &mut AllowanceWorkspace,
) -> f64 {
    let fold = fold_line(piece, centre).expect("straight").expect("a fold");
    for &p in &cut.points {
        assert!(fold.beyond(p) <= 0.0, "{what}: {p} is beyond the fold");
    }
    // The stretch on the fold: on it to the bit, all of the fold of the seam line, and as
    // much again at each end as the margin of the edge that arrives there is wide.
    let [first, last] = cut.fold.expect("a stretch on the fold");
    let dir = fold.dir();
    let along = |p: DVec2| (p - fold.ends[0]).dot(dir);
    let length = along(fold.ends[1]);
    assert_eq!(
        (fold.beyond(first), fold.beyond(last)),
        (0.0, 0.0),
        "{what}"
    );
    let count = piece.edges.len();
    let on_fold = fold.edges[0] as usize;
    let (before, after) = ((on_fold + count - 1) % count, (on_fold + 1) % count);
    for (over, width) in [
        (-along(first), widths[before]),
        (along(last) - length, widths[after]),
    ] {
        assert!(
            over >= 0.9 * width - 1e-4 && over <= 2.5 * width + 1e-4,
            "{what}: the fold goes on {over} mm past its end, next to a margin of {width}"
        );
    }

    let (whole, wide) = whole_of(piece, &fold, widths);
    let centre_x = fold.ends[0].x;
    let whole_cut = cut_of(&format!("{what}, whole"), &whole, &wide, centre_x, &[], ws);
    check(&format!("{what}, whole"), &whole, &wide, &whole_cut);
    let image: Vec<DVec2> = cut.points.iter().map(|&p| fold.mirror(p)).collect();
    let mut worst: f64 = 0.0;
    for line in [&cut.points, &image] {
        for (k, w) in line.windows(2).enumerate() {
            if fold.beyond(w[0]) == 0.0 && fold.beyond(w[1]) == 0.0 {
                continue;
            }
            for t in [0.0, 0.5, 1.0] {
                let p = w[0].lerp(w[1], t);
                let off = distance_to_line(&whole_cut.points, p);
                // The threshold is the derived one of `fold_props` (`open_tol`, in `allowance_common`):
                // the line within `SEAL_MM + GRID_TOL_MM`, a corner within that over the sine of its turn.
                let tol = open_tol(line, k, t);
                assert!(
                    off <= tol,
                    "{what}: {p}, opened, is {off} mm from the cutting line of the whole piece, more than {tol}"
                );
                worst = worst.max(off);
            }
        }
    }
    let (half, both) = (area(&cut.points), area(&whole_cut.points));
    assert!(
        (2.0 * half - both).abs() <= 0.5 + 1e-6 * both,
        "{what}: {half} mm² a half, {both} mm² the whole"
    );
    // The caps of the darts: those of the whole are those of the half and their images.
    assert_eq!(whole_cut.darts.len(), 2 * cut.darts.len(), "{what}: caps");
    worst
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_reference_garments_on_the_fold() {
    let mut ws = AllowanceWorkspace::new();
    let mut hem_ws = HemWorkspace::new();
    let mut other: Vec<DVec2> = Vec::new();
    let mut marks: Vec<NotchMark> = Vec::new();
    let mut worst: f64 = 0.0;
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &format!("{garment:?} {size}"), true);
            let outlines: Vec<&PatternPiece> = parts.iter().map(|part| &part.outline).collect();
            let kinds: Vec<_> = parts.iter().map(|p| p.kinds(CentreKind::Fold)).collect();
            let free = free_of(&parts);
            // No seam on a fold: the seams of the garment without a centre.
            let table = seam_table(&parts, &outlines, &kinds);
            let none = vec![Vec::new(); parts.len()];
            assert_same_seams(&table, &seam_table(&parts, &outlines, &none), "on the fold");

            for (p, part) in parts.iter().enumerate() {
                let what = format!("{garment:?} {size} {}", part.name);
                let piece = &part.outline;
                let on_fold = part.centre[0] as usize;
                let fold = fold_line(piece, &kinds[p])
                    .unwrap_or_else(|e| panic!("{what}: {e}"))
                    .expect("a fold");
                // One edge, upright to the bit, the top of the body at the top.
                assert_eq!(fold.edges, [part.centre[0]; 2], "{what}");
                let line = piece.edge_points(on_fold);
                assert_eq!(fold.ends, [line[0], line[line.len() - 1]], "{what}");
                assert!(
                    line.iter().all(|q| q.x.to_bits() == line[0].x.to_bits()),
                    "{what}"
                );
                assert_eq!(fold.dir().x, 0.0, "{what}");
                assert_eq!(table.seam_of(p, on_fold), None, "{what}");
                assert!(
                    table
                        .notches_of(p)
                        .iter()
                        .all(|n| n.edge as usize != on_fold)
                );

                // The other half: with the piece, one simple polygon, twice as large, the
                // same on both sides.
                assert_eq!(
                    unfolded(piece, &kinds[p], &mut other),
                    Ok(Some(fold)),
                    "{what}"
                );
                assert_eq!([other[0], other[other.len() - 1]], fold.ends, "{what}");
                let ring = piece.points.len() - 1;
                let (from, to) = (fold.at[1] as usize, fold.at[0] as usize);
                let steps = (to + ring - from) % ring;
                let mut whole: Vec<DVec2> = (0..steps)
                    .map(|k| piece.points[(from + k) % ring])
                    .collect();
                whole.extend_from_slice(&other[..other.len() - 1]);
                whole.push(piece.points[from]);
                if piece.welds.is_empty() {
                    assert!(is_simple(&whole), "{what}: the whole piece is not simple");
                }
                let both = area(&whole);
                assert!(
                    (both - 2.0 * area(&piece.points)).abs() <= 1e-6 * both,
                    "{what}"
                );
                for (k, &q) in other.iter().enumerate() {
                    let twin = piece.points[(to + ring - k) % ring];
                    assert_eq!(q.y.to_bits(), twin.y.to_bits(), "{what}");
                    assert!(
                        (q.x + twin.x - 2.0 * fold.ends[0].x).abs() <= 1e-9,
                        "{what}"
                    );
                    assert!(fold.beyond(q) >= 0.0 && fold.beyond(twin) <= 0.0, "{what}");
                }

                // The cutting line, as the garment would be sewn; the width asked for on
                // the fold is not read.
                let widths = sewn(piece, piece, &free[p]);
                let centre_x = fold.ends[0].x;
                let cut = cut_of(&what, piece, &widths, centre_x, &kinds[p], &mut ws);
                let mut bare = widths.clone();
                bare[on_fold] = 0.0;
                assert_eq!(
                    cut,
                    cut_of(&what, piece, &bare, centre_x, &kinds[p], &mut ws)
                );
                let off = opened(&what, piece, &kinds[p], &widths, &cut, &mut ws);
                worst = worst.max(off);
                // It is cut along the fold: one straight stretch, and more of it than with
                // a centre that only has no margin, which is turned up with the hem.
                let [first, last] = cut.fold.expect("on the fold");
                let stretch = cut
                    .points
                    .windows(2)
                    .filter(|w| fold.beyond(w[0]) == 0.0 && fold.beyond(w[1]) == 0.0)
                    .count();
                assert_eq!(stretch, 1, "{what}: {:?}", cut.points);
                // The notches of the other seams: one mark each, as without a fold.
                notch_marks(piece, &widths, &cut, table.notches_of(p), &mut marks);
                assert_eq!(marks.len(), table.notches_of(p).len(), "{what}");
                // What the fold costs: against the same piece with a centre that only
                // has no margin.
                let time = |centre: &[Option<CentreKind>], ws: &mut AllowanceWorkspace| {
                    let allowances = Allowances {
                        widths: &bare,
                        centre_x,
                        centre,
                    };
                    let mut line = CutLine::new();
                    let clock = std::time::Instant::now();
                    for _ in 0..50 {
                        cut_line(piece, allowances, ws, &mut line).expect("a cutting line");
                    }
                    clock.elapsed() / 50
                };
                let (plain, folded) = (time(&[], &mut ws), time(&kinds[p], &mut ws));
                println!(
                    "{what}: fold of {:.1} mm, {:.1} on the cutting line; opened, {off:.6} mm \
                     from the cutting line of the whole piece; {folded:?} ({plain:?} without \
                     the fold)",
                    fold.ends[0].distance(fold.ends[1]),
                    first.distance(last)
                );

                // A longer hem: the fold goes on straight, by as much.
                let mut hems = Vec::new();
                hem_edges(piece, &free[p], &mut hems);
                let Some(hem) = (0..piece.edges.len()).find(|&e| hems[e]) else {
                    continue;
                };
                let mm = if garment == Garment::Skirt {
                    400.0
                } else {
                    50.0
                };
                let mut long = piece.clone();
                let done = drop_hem(&mut long, &free[p], piece.edges[hem].curve, mm, &mut hem_ws)
                    .unwrap_or_else(|e| panic!("{what} by {mm}: {e}"));
                assert!(done.hems > 0, "{what}");
                let count = piece.edges.len();
                let next_to_hem =
                    hems[(on_fold + 1) % count] || hems[(on_fold + count - 1) % count];
                assert!(next_to_hem, "{what}: the centre comes down to the hem");
                let line = long.edge_points(on_fold);
                assert!(
                    line.iter().all(|q| q.x.to_bits() == line[0].x.to_bits()),
                    "{what}"
                );
                let grown = long.edges[on_fold].len_mm - piece.edges[on_fold].len_mm;
                assert!((grown - mm).abs() <= 1e-9, "{what}: longer by {grown}");
                let ends = prolonged_mm(&long, on_fold);
                assert!((ends[0] + ends[1] - mm).abs() <= 1e-9, "{what}: {ends:?}");
                let long_fold = fold_line(&long, &kinds[p])
                    .unwrap_or_else(|e| panic!("{what} by {mm}: {e}"))
                    .expect("a fold");
                let reach = long_fold.ends[0].distance(long_fold.ends[1]);
                assert!((reach - fold.ends[0].distance(fold.ends[1]) - mm).abs() <= 1e-9);
                let what = format!("{what} +{mm}");
                let widths = sewn(&long, piece, &free[p]);
                let cut = cut_of(&what, &long, &widths, centre_x, &kinds[p], &mut ws);
                worst = worst.max(opened(&what, &long, &kinds[p], &widths, &cut, &mut ws));
            }
        }
    }
    println!("on the fold: opened, {worst:.6} mm from the whole piece at most");
}

/// The same seams, runs and notches. A table also knows which pieces are on the centre.
fn assert_same_seams(a: &SeamTable, b: &SeamTable, what: &str) {
    assert_eq!(
        (&a.seams, &a.runs, &a.notches),
        (&b.seams, &b.runs, &b.notches),
        "{what}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_reference_garments_sewn_or_open_at_the_centre() {
    let mut ws = AllowanceWorkspace::new();
    let mut marks: Vec<NotchMark> = Vec::new();
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &what, false);
            let outlines: Vec<&PatternPiece> = parts.iter().map(|part| &part.outline).collect();
            let free = free_of(&parts);
            let none = vec![Vec::new(); parts.len()];
            let base = seam_table(&parts, &outlines, &none);
            // Open: a free edge, as it was.
            let open: Vec<_> = parts.iter().map(|p| p.kinds(CentreKind::Open)).collect();
            assert_same_seams(&seam_table(&parts, &outlines, &open), &base, &what);

            // Sewn: one seam more for each piece.
            let sewn_kinds: Vec<_> = parts.iter().map(|p| p.kinds(CentreKind::Seam)).collect();
            let table = seam_table(&parts, &outlines, &sewn_kinds);
            assert_eq!(table.seams.len(), base.seams.len() + parts.len(), "{what}");
            let rest: Vec<_> = table.seams.iter().filter(|s| !s.sides[1].twin).collect();
            for (seam, was) in rest.iter().zip(&base.seams) {
                assert_eq!(
                    (seam.arc, seam.kind, seam.sides),
                    (was.arc, was.kind, was.sides)
                );
                assert_eq!(seam.len_mm.map(f64::to_bits), was.len_mm.map(f64::to_bits));
            }
            let named: String = table
                .seams
                .iter()
                .map(|s| letters(s.label).to_string())
                .collect();
            println!("{what}: seams {named}, along the centre:");
            for (p, part) in parts.iter().enumerate() {
                let what = format!("{what} {}", part.name);
                let piece = &part.outline;
                let on_centre = part.centre[0] as usize;
                let label = table
                    .label_of(p, on_centre)
                    .expect("a letter on the centre");
                let seam = table.seams[label as usize];
                assert_eq!(seam.kind, SeamKind::Join, "{what}");
                assert_eq!(
                    seam.sides[0],
                    mou_pattern::seams::SeamSide {
                        piece: p as u32,
                        edge: on_centre as u32,
                        reversed: false,
                        twin: false,
                    }
                );
                assert_eq!(
                    seam.sides[1],
                    mou_pattern::seams::SeamSide {
                        twin: true,
                        ..seam.sides[0]
                    }
                );
                // The two sides: one edge, the same to the bit.
                let len = piece.edges[on_centre].len_mm;
                assert_eq!(seam.len_mm.map(f64::to_bits), [len.to_bits(); 2], "{what}");
                assert_eq!(seam.diff_mm(), 0.0, "{what}");
                // After the seams of the pieces before it, before those of the pieces
                // after it.
                for other in &table.seams {
                    let ids = other.sides.map(|side| parts[side.piece as usize].id);
                    let greater = ids[0].max(ids[1]);
                    if greater != part.id {
                        assert_eq!(other.label < label, greater < part.id, "{what}");
                    }
                }
                // Its notches: on the piece once, every 100 mm from the first point of the
                // edge, none nearer to its ends than the clearance.
                let on: Vec<_> = table
                    .notches_of(p)
                    .iter()
                    .filter(|n| n.seam == label)
                    .collect();
                let room = ((len - NOTCH_CLEARANCE_MM) / NOTCH_SPACING_MM).floor() as usize;
                assert!(
                    on.len() <= room && on.len() + 1 >= room,
                    "{what}: {} of {room}",
                    on.len()
                );
                for notch in &on {
                    assert_eq!(
                        (notch.kind, notch.mate),
                        (NotchKind::Along, NO_NOTCH),
                        "{what}"
                    );
                    assert_eq!(notch.edge as usize, on_centre, "{what}");
                    let k = (notch.s_mm / NOTCH_SPACING_MM).round();
                    assert!((notch.s_mm - k * NOTCH_SPACING_MM).abs() <= 1e-9, "{what}");
                    assert!(
                        notch.s_mm >= NOTCH_CLEARANCE_MM && notch.s_mm <= len - NOTCH_CLEARANCE_MM
                    );
                    assert!(distance_to_line(piece.edge_points(on_centre), notch.at) <= 1e-9);
                }
                println!(
                    "  {}: {} of {len:.1} mm, {} notches",
                    part.name,
                    letters(label),
                    on.len()
                );

                // The margin: that of any seam. The cutting line does not read the kind.
                let widths = sewn(piece, piece, &free[p]);
                let centre_x = piece.edge_points(on_centre)[0].x;
                let plain = cut_of(&what, piece, &widths, centre_x, &[], &mut ws);
                for kinds in [&sewn_kinds[p], &open[p]] {
                    assert_eq!(
                        cut_of(&what, piece, &widths, centre_x, kinds, &mut ws),
                        plain
                    );
                }
                assert_eq!(plain.fold, None, "{what}");
                check(&what, piece, &widths, &plain);
                notch_marks(piece, &widths, &plain, table.notches_of(p), &mut marks);
                for mark in &marks {
                    let notch = table.notches_of(p)[mark.notch as usize];
                    if notch.seam == label {
                        assert_eq!(mark.kind, NotchMarkKind::Snip, "{what}");
                        assert!(distance_to_line(&plain.points, mark.from) < 1e-6, "{what}");
                    }
                }
            }

            // The letters that are there stay when a piece is added.
            let first = seam_table(&parts[..1], &outlines[..1], &sewn_kinds[..1]);
            assert!(!first.seams.is_empty(), "{what}");
            for seam in &first.seams {
                let same = table.seams[seam.label as usize];
                assert_eq!((same.arc, same.sides), (seam.arc, seam.sides), "{what}");
            }
            // And the first on the fold, the second sewn: the default of a piece that
            // touches the centre twice, on two pieces.
            let mut mixed = sewn_kinds.clone();
            mixed[0] = parts[0].kinds(CentreKind::Fold);
            let table = seam_table(&parts, &outlines, &mixed);
            assert_eq!(
                table.seams.len(),
                base.seams.len() + parts.len() - 1,
                "{what}"
            );
            assert_eq!(
                table.seam_of(0, parts[0].centre[0] as usize),
                None,
                "{what}"
            );
        }
    }
}

/// Draws the front of the bodice and of the skirt at the size of the documents, on the fold
/// and sewn at the centre, into `target/piega/`: cutting line, seam line, notches, letters;
/// on the fold also the other half, lighter, the fold and the marks at its two ends.
///
/// ```text
/// cargo test -p mou-core --release --test centre_golden pictures -- --ignored
/// ```
#[test]
#[ignore = "writes pictures to look at"]
#[allow(clippy::too_many_lines)]
fn pictures_of_the_centre() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/piega");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    let mut ws = AllowanceWorkspace::new();
    let path = |points: &[DVec2], by: DVec2| {
        let mut d = String::new();
        for (k, p) in points.iter().enumerate() {
            let p = *p + by;
            let verb = if k == 0 { "M" } else { "L" };
            write!(d, "{verb}{:.3} {:.3} ", p.x, p.y).expect("text");
        }
        d
    };
    for garment in Garment::ALL {
        let engine = garment_at(garment, GOLDEN_SIZE);
        for kind in [CentreKind::Fold, CentreKind::Seam] {
            let what = format!("{garment:?} {GOLDEN_SIZE}");
            let parts = parts_of(&engine, &what, kind == CentreKind::Fold);
            let outlines: Vec<&PatternPiece> = parts.iter().map(|part| &part.outline).collect();
            let kinds: Vec<_> = parts.iter().map(|p| p.kinds(kind)).collect();
            let free = free_of(&parts);
            let table = seam_table(&parts, &outlines, &kinds);
            // The front: the first piece.
            let (p, part) = (0, &parts[0]);
            let piece = &part.outline;
            let widths = sewn(piece, piece, &free[p]);
            let on_centre = part.centre[0] as usize;
            let centre_x = piece.edge_points(on_centre)[0].x;
            let cut = cut_of(&what, piece, &widths, centre_x, &kinds[p], &mut ws);
            let mut marks = Vec::new();
            notch_marks(piece, &widths, &cut, table.notches_of(p), &mut marks);
            let fold = fold_line(piece, &kinds[p]).expect("a line");
            // Room for the other half.
            let mut low = cut.bbox[0];
            let mut high = cut.bbox[1];
            if let Some(fold) = &fold {
                for &q in &cut.points {
                    low = low.min(fold.mirror(q));
                    high = high.max(fold.mirror(q));
                }
            }
            let by = DVec2::splat(15.0) - low;
            let size = high - low + DVec2::splat(30.0);
            let mut body = String::new();
            let mut draw = |d: String, style: &str| {
                writeln!(body, "<path d=\"{d}\" {style}/>").expect("text");
            };
            if let Some(fold) = &fold {
                // The other half: cutting line and seam line, lighter.
                let image: Vec<DVec2> = cut.points.iter().map(|&q| fold.mirror(q)).collect();
                draw(
                    format!("{}Z", path(&image[..image.len() - 1], by)),
                    "fill=\"#f7f5f0\" stroke=\"#aaa\" stroke-width=\"0.4\"",
                );
                let mut other = Vec::new();
                unfolded(piece, &kinds[p], &mut other).expect("the other half");
                draw(
                    path(&other, by),
                    "fill=\"#fff\" stroke=\"#9db4d8\" stroke-width=\"0.35\" stroke-dasharray=\"3 1.5\"",
                );
            }
            draw(
                format!("{}Z", path(&cut.points[..cut.points.len() - 1], by)),
                "fill=\"#f3efe6\" stroke=\"#111\" stroke-width=\"0.5\"",
            );
            draw(
                format!("{}Z", path(&piece.points[..piece.points.len() - 1], by)),
                "fill=\"#fff\" stroke=\"#1a4fa0\" stroke-width=\"0.35\" stroke-dasharray=\"3 1.5\"",
            );
            for cap in &cut.darts {
                for (mouth, leg) in cap.mouth.iter().zip(cap.legs) {
                    draw(
                        path(&[*mouth, leg], by),
                        "fill=\"none\" stroke=\"#1a4fa0\" stroke-width=\"0.35\" stroke-dasharray=\"3 1.5\"",
                    );
                }
            }
            if let (Some(fold), Some(on_cut)) = (&fold, cut.fold) {
                // The fold, dash and dot, as long as it is on the cutting line; a mark at
                // each of its ends on the seam line.
                draw(
                    path(&on_cut, by),
                    "fill=\"none\" stroke=\"#c22\" stroke-width=\"0.8\" stroke-dasharray=\"8 2 1 2\"",
                );
                let across = DVec2::new(-fold.dir().y, fold.dir().x);
                for end in fold.ends {
                    draw(
                        path(&[end + 5.0 * across, end - 5.0 * across], by),
                        "fill=\"none\" stroke=\"#c22\" stroke-width=\"0.8\"",
                    );
                }
            }
            for mark in &marks {
                let colour = match mark.kind {
                    NotchMarkKind::Snip => "#111",
                    NotchMarkKind::Mark => "#c22",
                };
                draw(
                    path(&[mark.from, mark.to], by),
                    &format!("fill=\"none\" stroke=\"{colour}\" stroke-width=\"0.7\""),
                );
            }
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
                let width = if kinds[p][e] == Some(CentreKind::Fold) {
                    "piega".to_owned()
                } else {
                    format!("{:.0}", widths[e])
                };
                writeln!(
                    body,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"6\" \
                     text-anchor=\"middle\">{letter}{width}</text>",
                    text.x, text.y
                )
                .expect("text");
            }
            let label = piece.label_at + by;
            writeln!(
                body,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"9\" \
                 text-anchor=\"middle\">{} {GOLDEN_SIZE}</text>",
                label.x, label.y, part.name
            )
            .expect("text");
            // A square sheet: the previews of the system crop anything else.
            let sheet = size.max_element();
            let svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sheet:.0}mm\" \
                 height=\"{sheet:.0}mm\" viewBox=\"0 0 {sheet:.1} {sheet:.1}\">\n<rect \
                 width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n{body}</svg>\n"
            );
            let name = format!(
                "{}-{GOLDEN_SIZE}-davanti-{}.svg",
                garment.dir(),
                if kind == CentreKind::Fold {
                    "piega"
                } else {
                    "cucitura"
                }
            );
            std::fs::write(dir.join(&name), svg).expect("a picture");
            println!("{}", dir.join(&name).display());
        }
    }
}
