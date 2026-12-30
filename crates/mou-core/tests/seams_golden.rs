//! The seams of the reference garments (M2-T21): skirt and bodice of `tests/golden/` at the
//! sizes 38, 44 and 54.
//!
//! Only what holds whatever the lines of the garments are exactly (they are being worked
//! on): the number of seams is the one the make of the garment gives; the two sides of every
//! seam between front and back, and the two lips of every dart, differ by less than 0.1 mm
//! on what is printed; a line in two stretches adds up on both pieces; the two notches of a
//! pair are at the same distance from the start of their seam to 0.1 mm; where a dart of one
//! piece divides a seam, the other piece has a notch; the letters are the same at every
//! size. The lengths are printed, not pinned.
//!
//! With fullness (M3-T22, D52): ratios of 1 give the table there was without ratios; a piece
//! whose outline is one and a half times as large, said to be opened by 1.5, matches every
//! piece it is sewn to, and said to be opened by 1.4 matches none; the notches of a pair are
//! at the same fraction of their two edges; a dart is never gathered. The outline is scaled
//! here, not opened by `spread` (T21, wired in by T24): what the seams read is a length and
//! a ratio, and a uniform scale is the simplest way to make every edge that much longer.
//!
//! Kept here for the reason `piece_golden.rs` is: this crate is the first that has the
//! documents, the engine and the pieces together.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec3;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};
use mou_pattern::seams::{
    NO_NOTCH, NotchKind, SEAM_TOL_MM, SeamFit, SeamInput, SeamKind, SeamTable, letters, seams,
};

/// The two sides of a seam, the two lips of a dart, and the two notches of a pair, on the
/// printed outline: mm (the criterion of the stage; the reference garments allow 1 mm).
const SIDES_MM: f64 = 0.1;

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
                outline: printed,
            }
        })
        .collect()
}

/// What the make of a garment gives: seams between the pieces, how many lines they are
/// the stretches of, and darts on the front and on the back.
fn expected(garment: Garment) -> (usize, usize, [usize; 2]) {
    match garment {
        // The side; one dart on the back and none on the front.
        Garment::Skirt => (1, 1, [0, 1]),
        // Shoulder and side, each in two stretches (a dart of one of the two pieces
        // arrives in between); two darts on the front and two on the back.
        Garment::Bodice => (4, 2, [2, 2]),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_reference_garments_have_seams_that_match_on_paper() {
    let mut table = SeamTable::new();
    let mut worst_join: f64 = 0.0;
    let mut worst_dart: f64 = 0.0;
    let mut worst_notch: f64 = 0.0;
    for garment in Garment::ALL {
        // The seams as (line, kind, pieces) in the order of their letters: the same at
        // every size.
        let mut letters_at: Vec<Vec<(u32, SeamKind, [u32; 2])>> = Vec::new();
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &what);
            assert_eq!(parts.len(), 2, "{what}: front and back");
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
            seams(&inputs, &mut table);
            let clock = std::time::Instant::now();
            seams(&inputs, &mut table);
            let took = clock.elapsed();
            // The same bytes from a table that held nothing.
            let mut again = SeamTable::new();
            seams(&inputs, &mut again);
            assert_eq!(again.seams, table.seams, "{what}");
            assert_eq!(again.notches, table.notches, "{what}");
            assert_eq!(again.runs, table.runs, "{what}");

            let (joins, lines, darts_each) = expected(garment);
            let count = |kind| table.seams.iter().filter(|s| s.kind == kind).count();
            for seam in &table.seams {
                let names = seam
                    .sides
                    .map(|side| parts[side.piece as usize].name.as_str());
                println!(
                    "{what}: {} {:?} line {} {} | {}: {:.3} and {:.3} mm, {:+.4}",
                    letters(seam.label),
                    seam.kind,
                    seam.curve,
                    names[0],
                    names[1],
                    seam.len_mm[0],
                    seam.len_mm[1],
                    seam.diff_mm()
                );
                assert_eq!(
                    seam.fit_within(SIDES_MM),
                    SeamFit::Matched,
                    "{what}: seam {}",
                    letters(seam.label)
                );
                let worst = match seam.kind {
                    SeamKind::Join => &mut worst_join,
                    SeamKind::Dart => &mut worst_dart,
                };
                *worst = worst.max(seam.diff_mm().abs());
            }
            assert_eq!(
                count(SeamKind::Join),
                joins,
                "{what}: seams between the pieces"
            );
            for (p, part) in parts.iter().enumerate() {
                let darts = table
                    .seams
                    .iter()
                    .filter(|s| s.kind == SeamKind::Dart && s.sides[0].piece as usize == p)
                    .count();
                assert_eq!(darts, darts_each[p], "{what}: darts of {}", part.name);
            }
            assert_eq!(
                table.seams.len(),
                joins + darts_each[0] + darts_each[1],
                "{what}"
            );

            // The lines between the pieces, each the sum of its stretches.
            let runs: Vec<_> = table
                .runs
                .iter()
                .filter(|run| table.seams[run.seams.start as usize].kind == SeamKind::Join)
                .collect();
            assert_eq!(runs.len(), lines, "{what}: lines between the pieces");
            let mut divided = 0;
            for run in &runs {
                assert_eq!(run.seams.len() * lines, joins, "{what}");
                assert!(run.diff_mm().abs() < SIDES_MM, "{what}: {}", run.diff_mm());
                divided += run.seams.len() - 1;
                println!(
                    "{what}: line {} in {} stretches: {:.3} and {:.3} mm",
                    run.curve,
                    run.seams.len(),
                    run.len_mm[0],
                    run.len_mm[1]
                );
            }

            // Notches: pairs at the same distance from the start of the seam; one where a
            // seam is divided, on the piece whose outline goes straight on.
            let mut split = 0;
            for (p, part) in parts.iter().enumerate() {
                let of = table.notches_of(p);
                for notch in of {
                    match notch.kind {
                        NotchKind::Along => {
                            let mate = table.notches[notch.mate as usize];
                            let apart = (mate.from_start_mm - notch.from_start_mm).abs();
                            assert!(apart < SIDES_MM, "{what}: notches {apart} mm apart");
                            worst_notch = worst_notch.max(apart);
                        }
                        NotchKind::Split => {
                            assert_eq!(notch.mate, NO_NOTCH);
                            split += 1;
                        }
                    }
                }
                println!(
                    "{what}: {} has {} notches ({} where a seam is divided)",
                    part.name,
                    of.len(),
                    of.iter().filter(|n| n.kind == NotchKind::Split).count()
                );
            }
            assert_eq!(split, divided, "{what}: notches where a seam is divided");
            println!(
                "{what}: {} seams, {} notches, {:.1} µs",
                table.seams.len(),
                table.notches.len(),
                1e6 * took.as_secs_f64()
            );
            letters_at.push(
                table
                    .seams
                    .iter()
                    .map(|s| (s.curve, s.kind, s.sides.map(|side| side.piece)))
                    .collect(),
            );
        }
        assert!(letters_at.windows(2).all(|w| w[0] == w[1]), "{garment:?}");
    }
    println!(
        "worst difference: seams {worst_join:.4} mm, darts {worst_dart:.4} mm, pairs of \
         notches {worst_notch:.4} mm"
    );
}

/// `outline`, `by` times as large: every edge that much longer, measured again on its points.
fn scaled(outline: &PatternPiece, by: f64) -> PatternPiece {
    let mut large = outline.clone();
    for point in &mut large.points {
        *point *= by;
    }
    for e in 0..large.edges.len() {
        let len: f64 = large
            .edge_points(e)
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        large.edges[e].len_mm = len;
    }
    large.bbox = large.bbox.map(|corner| corner * by);
    large.grain = large.grain.map(|end| end * by);
    large.label_at *= by;
    large.label_room_mm *= by;
    large
}

#[test]
#[allow(clippy::too_many_lines)]
fn a_side_opened_on_purpose_matches_by_its_sewn_length() {
    /// By how much the second piece is made larger.
    const OPENED: f64 = 1.5;
    let mut plain = SeamTable::new();
    let mut table = SeamTable::new();
    let mut gathered = 0;
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let what = format!("{garment:?} {size}");
            let engine = garment_at(garment, size);
            let parts = parts_of(&engine, &what);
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
            seams(&inputs, &mut plain);

            // Every ratio 1: the table there was, to the bit.
            let ones: Vec<Vec<f64>> = parts
                .iter()
                .map(|part| vec![1.0; part.mesh.rim_arcs.len()])
                .collect();
            let said: Vec<SeamInput<'_>> = inputs
                .iter()
                .zip(&ones)
                .map(|(input, ones)| SeamInput {
                    fullness: ones,
                    ..*input
                })
                .collect();
            seams(&said, &mut table);
            assert_eq!(table, plain, "{what}: ratios of 1");
            for seam in &plain.seams {
                assert_eq!(
                    seam.sewn_mm().map(f64::to_bits),
                    seam.len_mm.map(f64::to_bits)
                );
                assert_eq!(seam.gather(), None, "{what}");
            }

            // The second piece one and a half times as large, and said to be.
            let large = scaled(&parts[1].outline, OPENED);
            for (ratio, matched) in [(OPENED, true), (1.4, false)] {
                let opened = vec![ratio; parts[1].mesh.rim_arcs.len()];
                let with: Vec<SeamInput<'_>> = inputs
                    .iter()
                    .enumerate()
                    .map(|(p, input)| SeamInput {
                        outline: if p == 1 { &large } else { input.outline },
                        fullness: if p == 1 { &opened } else { &[] },
                        ..*input
                    })
                    .collect();
                seams(&with, &mut table);
                assert_eq!(table.seams.len(), plain.seams.len(), "{what}");
                for (seam, old) in table.seams.iter().zip(&plain.seams) {
                    let letter = letters(seam.label);
                    assert_eq!((seam.kind, seam.sides), (old.kind, old.sides), "{what}");
                    match seam.kind {
                        // A dart is never gathered: its ratios are not read, and its two
                        // lips, both that much longer, still match.
                        SeamKind::Dart => {
                            assert_eq!(seam.fullness, [1.0; 2], "{what}: dart {letter}");
                            assert_eq!(seam.gather(), None, "{what}: dart {letter}");
                            assert_eq!(seam.fit(), SeamFit::Matched, "{what}: dart {letter}");
                            assert_eq!(seam.sewn_mm(), seam.len_mm, "{what}: dart {letter}");
                        }
                        SeamKind::Join => {
                            let side = usize::from(seam.sides[1].piece == 1);
                            assert_eq!(seam.sides[side].piece, 1, "{what}: seam {letter}");
                            let gather = seam.gather().expect("a gathered side");
                            assert_eq!((gather.side, gather.ratio), (side, ratio), "{what}");
                            assert_eq!(gather.from_mm, seam.len_mm[side]);
                            assert_eq!(gather.to_mm, seam.len_mm[1 - side]);
                            assert!(!gather.is_ease());
                            assert!(
                                (seam.len_mm[side] - OPENED * old.len_mm[side]).abs() < 1e-6,
                                "{what}: seam {letter}"
                            );
                            if matched {
                                // As sewn the two sides differ by what they did.
                                assert!(
                                    (seam.diff_mm() - old.diff_mm()).abs() < 1e-6,
                                    "{what}: seam {letter}"
                                );
                                assert_eq!(seam.fit_within(SIDES_MM), SeamFit::Matched);
                                assert_eq!(seam.fit(), SeamFit::Matched);
                                gathered += 1;
                            } else {
                                let SeamFit::Off { mm } = seam.fit() else {
                                    panic!("{what}: seam {letter} is {:?}", seam.fit());
                                };
                                // Taken up by less than it was opened: that side is
                                // longer, as sewn, by the difference.
                                let more = seam.len_mm[side] * (1.0 / ratio - 1.0 / OPENED);
                                let more = if side == 1 { more } else { -more };
                                assert!(mm.abs() > SEAM_TOL_MM, "{what}: seam {letter}");
                                assert!((mm - old.diff_mm() - more).abs() < 1e-6, "{what}");
                            }
                        }
                    }
                }
                for (run, old) in table.runs.iter().zip(&plain.runs) {
                    let joined = table.seams[run.seams.start as usize].kind == SeamKind::Join;
                    if matched || !joined {
                        // The lips of a dart of the larger piece differ by that much more.
                        let slack = if joined { 1e-6 } else { SIDES_MM };
                        assert!((run.diff_mm() - old.diff_mm()).abs() < slack, "{what}");
                        assert_eq!(run.fit(), SeamFit::Matched, "{what}");
                    } else {
                        assert!(matches!(run.fit(), SeamFit::Off { .. }), "{what}");
                    }
                }
                // The two notches of a pair are at the same fraction of their two edges,
                // so on the gathered side they are that much further along.
                let mut pairs = 0;
                for notch in table.notches_of(0) {
                    if notch.kind != NotchKind::Along {
                        continue;
                    }
                    let mate = table.notches[notch.mate as usize];
                    let seam = table.seams[notch.seam as usize];
                    let lens = |piece: u32, edge: u32| {
                        let side = seam
                            .sides
                            .iter()
                            .position(|s| (s.piece, s.edge) == (piece, edge));
                        seam.len_mm[side.expect("a side of the seam")]
                    };
                    let (len, other) = (lens(notch.piece, notch.edge), lens(mate.piece, mate.edge));
                    let fractions = [notch.from_start_mm / len, mate.from_start_mm / other];
                    assert!(
                        (fractions[0] - fractions[1]).abs() < 1e-12,
                        "{what}: {fractions:?}"
                    );
                    if seam.kind == SeamKind::Join {
                        assert_eq!(mate.piece, 1, "{what}");
                        let apart = mate.from_start_mm / OPENED - notch.from_start_mm;
                        assert!(apart.abs() < 2.0 * SIDES_MM, "{what}: {apart} mm");
                        pairs += 1;
                    }
                }
                // The same pairs between the two pieces as without ratios, where the
                // sides match as sewn.
                let before = plain
                    .notches_of(0)
                    .iter()
                    .filter(|n| {
                        n.kind == NotchKind::Along
                            && plain.seams[n.seam as usize].kind == SeamKind::Join
                    })
                    .count();
                if matched {
                    assert_eq!(pairs, before, "{what}: pairs of notches");
                }
                println!("{what}: opened by {OPENED}, said {ratio}: {pairs} pairs of notches");
            }
        }
    }
    assert!(gathered >= 15, "{gathered} gathered seams");
}
