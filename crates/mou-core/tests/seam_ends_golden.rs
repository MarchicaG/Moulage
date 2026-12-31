//! Where the allowance of a seam ends on the two pieces it joins (D152): every garment of
//! `tests/golden/`, at the sizes of the goldens and at 46, with the margins of its document and
//! with 0 and 5 mm on its free edges that are no hems, as a neckline that is bound (D155).
//!
//! Whoever sews lays the cut edges of the two pieces together and sews at the margin from
//! them. So at each end of a seam the cut edge must go past the seam line by the same length
//! on both pieces (the **overhang**): if it does not, matching the ends of the cut edges
//! shifts one stitching line along the other by the difference.
//!
//! The overhang is read from the cutting line alone: along a line parallel to the seam,
//! [`PROBE_MM`] inside its cut edge, how far past the end of the seam the paper goes, or, if
//! the margin is cut away before it, how far before: the line is followed from
//! [`PROBE_BACK_MM`] inside the seam, along its curve.
//!
//! Not measured: an end at a dart, at the fold, or where the outline runs on (no corner: the
//! seam goes on in the next stretch); and the end of a side at a hem, which is sewn on through
//! the margin of the hem, down to its raw edge, as deep on both pieces. A waist with a skirt
//! sewn below it is no hem (D154): its ends, and those of the sides that arrive at it, are
//! measured as all the others.
//!
//! The same with a zip on each sewn line in turn (M8-T09), whose margin is 15 mm. The seams
//! **along** it have that margin on both pieces, and end together as the others do. A seam that
//! **meets** it does not always: its cut edge goes past its end by the margin of the edge
//! beside it, and where only one of the two pieces has the zip there (the armhole over a side
//! with a zip: the bodice has it, the sleeve has not) one goes 15 mm and the other 10. That is
//! the limit written in D163, kept because the margin of a line belongs to the whole line, and
//! a seam sewn from its notches is not moved by it. What is held here is that the two are off
//! by that difference and no more.
//!
//! Kept here for the reason `piece_golden.rs` is: the garments, the engine and the cutting
//! lines are together from this crate up.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine, GestureId, Mode,
    PatternEdgeKind,
};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{SeamKind, SeamSide, letters};

/// The sizes of the goldens (38, 44, 54), and 46, where the defect was seen too.
const SIZES: [u32; 4] = [38, 44, 46, 54];

/// The two overhangs of a seam end may differ by this, mm: what is not seen when two cut edges
/// are laid together by hand, and the tolerance of the goldens on the lengths of a seam.
const MATCH_MM: f64 = 1.0;

/// The line the overhang is read on is this far inside the cut edge, mm: enough to be clear
/// of the cut edge itself, so little that a slanted end moves the reading by a few hundredths.
const PROBE_MM: f64 = 0.05;

/// How far inside the seam the reading starts, mm (half the seam, if that is less), and its
/// step: more than a margin of 10 loses at a corner of 45° if it is cut along the line of a
/// neighbour that has none.
const PROBE_BACK_MM: f64 = 15.0;
const PROBE_STEP_MM: f64 = 0.02;

/// The margins of the free edges that are no hems, mm: those of the document, and these.
const FREE_MM: [Option<f64>; 3] = [None, Some(0.0), Some(5.0)];

/// The largest difference between the overhangs of any seam end, mm. Where the lines that cross
/// the seam make an angle there (a neckline with a point at the shoulder) the two corners are
/// not alike, and neither piece knows the other's: see "The limit" in D152.
const KINKED_MM: f64 = 3.0;

/// The one seam end over [`KINKED_MM`], with what it is, mm: free edge 5, seam 10, corners of
/// 109.4° and 90.6°, so an angle of 20° on the line across the seam. To close it each piece
/// must be told, for both ends of each of its edges, the angle and the next margin of the
/// other piece ("The limit" in D155).
const KINKED_KNOWN: (&str, u32, Option<f64>, f64) = ("abito-monospalla", 46, Some(5.0), 3.2);

/// The same along a zip, whose margin of 15 mm makes the limit of D152 wider in proportion, and
/// more at a sharp corner: about 6 mm where the inside leg of the trousers leaves the crotch.
/// It bounds the seams along the zip; for those it meets the margins beside them are counted.
const ZIP_KINKED_MM: f64 = 6.5;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

fn garments() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(golden_dir())
        .expect("tests/golden")
        .filter_map(Result::ok)
        .filter(|e| e.path().join("project.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The garment on the body of `size`, as its document has it, in the pattern mode and
/// settled; with `free` mm on the free edges that are no hems, if it is given.
fn garment_at(name: &str, size: u32, free: Option<f64>) -> Engine {
    let path = golden_dir().join(name).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let settle = |engine: &mut Engine| {
        assert!(
            engine.settle() < mou_core::SETTLE_MAX_UPDATES,
            "{name} {size}: the pattern never settles"
        );
    };
    settle(&mut engine);
    if free.is_some() {
        let pieces = &engine.scene().pattern.view().pieces;
        let edges: Vec<EdgeKey> = pieces
            .iter()
            .flat_map(|p| p.edges.iter().map(move |e| (p.id, e)))
            .filter(|(_, e)| e.kind == PatternEdgeKind::Free && !e.hem)
            .map(|(piece, e)| EdgeKey {
                piece,
                curve: e.curve,
            })
            .collect();
        for edge in edges {
            let edit = Edit::SetEdgeAllowance { edge, mm: free };
            engine.submit(Command::Edit {
                edit,
                gesture: None,
            });
        }
        settle(&mut engine);
    }
    engine
}

/// One end of a seam on one of its two pieces.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// The angle of the piece at the end of the seam, degrees.
    angle: f64,
    margin: f64,
    /// The margin of the edge beside the seam there, mm.
    beside: f64,
    /// How far the cut edge of the seam goes past the end of the seam, mm.
    overhang: f64,
    /// The line across the seam there: the curve of the edge beside it.
    across: CurveId,
    /// The seam faces down, and is the waist of a bodice: a hem, if nothing were sewn to it.
    waist: bool,
}

/// The unit vector from the end of `edge` (its last point if `at_end`) into the edge.
fn into_edge(piece: &PatternPiece, edge: usize, at_end: bool) -> DVec2 {
    let points = piece.edge_points(edge);
    let (end, next) = if at_end {
        (points[points.len() - 1], points[points.len() - 2])
    } else {
        (points[0], points[1])
    };
    (next - end).normalize()
}

/// The angle between the outward normal of the chord of `edge` and the feet, degrees.
fn tilt(piece: &PatternPiece, edge: usize) -> f64 {
    let points = piece.edge_points(edge);
    let chord = points[points.len() - 1] - points[0];
    (chord.x / chord.length()).acos().to_degrees()
}

/// How far from `from` along `dir` the closed line `line` is first met; `None` if it is not.
fn first_hit(line: &[DVec2], from: DVec2, dir: DVec2) -> Option<f64> {
    line.windows(2)
        .filter_map(|w| {
            let (span, to) = (w[1] - w[0], w[0] - from);
            let across = dir.perp_dot(span);
            let (t, u) = (to.perp_dot(span) / across, to.perp_dot(dir) / across);
            (t >= 0.0 && (0.0..=1.0).contains(&u)).then_some(t)
        })
        .min_by(f64::total_cmp)
}

/// Whether `p` is inside the closed line `line` (even–odd).
fn inside(line: &[DVec2], p: DVec2) -> bool {
    line.windows(2)
        .filter(|w| (w[0].y <= p.y) != (w[1].y <= p.y))
        .filter(|w| w[0].lerp(w[1], (p.y - w[0].y) / (w[1].y - w[0].y)).x > p.x)
        .count()
        % 2
        == 1
}

/// How far past the end of a seam the paper cut along `cut` goes, on the line `depth` mm out of
/// it, mm; negative if it stops before. `seam` runs from that end into the seam, `side` is 1
/// if the piece is on its right, with y down, and -1 if on its left.
fn overhang(cut: &[DVec2], seam: &[DVec2], depth: f64, side: f64) -> f64 {
    let length: f64 = seam.windows(2).map(|w| w[0].distance(w[1])).sum();
    let back = PROBE_BACK_MM.min(0.5 * length);
    let mut at = 0.0;
    let mut missing: Option<f64> = None;
    for w in seam.windows(2) {
        let len = w[0].distance(w[1]);
        let dir = (w[1] - w[0]) / len;
        let out = side * DVec2::new(dir.y, -dir.x);
        let mut s = PROBE_STEP_MM;
        while s < len && at + s < back {
            if !inside(cut, w[0] + s * dir + depth * out) {
                missing = Some(at + s);
            }
            s += PROBE_STEP_MM;
        }
        at += len;
        if at >= back {
            break;
        }
    }
    if let Some(missing) = missing {
        return -missing;
    }
    let dir = (seam[1] - seam[0]).normalize();
    let out = side * DVec2::new(dir.y, -dir.x);
    let from = seam[0] + PROBE_STEP_MM * dir + depth * out;
    first_hit(cut, from, -dir).expect("the paper ends") - PROBE_STEP_MM
}

/// The end (`at_end` of the outline's own direction) of side `side` of a seam, if the piece has
/// a corner there between two edges with a margin.
fn corner(engine: &Engine, side: &SeamSide, at_end: bool) -> Option<Corner> {
    let scene = &engine.scene().pattern;
    let table = scene.seams();
    let k = side.piece as usize;
    let id = scene.seam_pieces().nth(k).expect("a piece");
    let piece = scene.opened(id).expect("an outline");
    let cut = scene.cut_line(id).expect("a cutting line");
    let (edge, count) = (side.edge as usize, piece.edges.len());
    let next = (edge + if at_end { 1 } else { count - 1 }) % count;
    let dart = |e: usize| {
        table
            .seam_of(k, e)
            .is_some_and(|s| table.seams[s as usize].kind == SeamKind::Dart)
    };
    let centre = scene
        .centre_kinds(id)
        .and_then(|kinds| kinds.get(next).copied().flatten());
    if dart(next) || centre == Some(CentreKind::Fold) {
        return None;
    }
    let margin = |e: usize| {
        let edge = EdgeKey {
            piece: id,
            curve: CurveId(piece.edges[e].curve),
        };
        scene.allowance(edge, &engine.document().edges)
    };
    let points = piece.edge_points(edge);
    let into = into_edge(piece, edge, at_end);
    let other = into_edge(piece, next, !at_end);
    // Out of the piece: the outline has it on its left, with y down.
    let out = if at_end {
        DVec2::new(into.y, -into.x)
    } else {
        DVec2::new(-into.y, into.x)
    };
    let angle = into.angle_to(other).abs().to_degrees();
    // A turn under 30° is no corner (`CORNER_TURN_MIN_DEG`); one into the piece neither.
    if angle > 150.0 || other.dot(out) > 0.0 && angle > 90.0 && into.dot(other) > 0.0 {
        return None;
    }
    let (here, there) = (tilt(piece, edge), tilt(piece, next));
    // "Corner of a hem" in `mou_pattern::allowance`: which of the two is turned up, if
    // nothing is sewn to it.
    let faces_down = |low: f64, high: f64| low <= 60.0 && high - low >= 15.0;
    if faces_down(there, here) && table.seam_of(k, next).is_none() {
        return None;
    }
    let mut seam = points.to_vec();
    if at_end {
        seam.reverse();
    }
    let side = if at_end { 1.0 } else { -1.0 };
    // Past a buttoned centre the cut edge runs on over the lap, and bends away from the last
    // chord of the seam: probed just inside it, the line would leave through it before the side of
    // the lap. Half way down the margin it meets that side.
    let buttoned = scene
        .laps()
        .held()
        .any(|l| l.piece as usize == k && l.edge as usize == next);
    let depth = if buttoned {
        0.5 * margin(edge)
    } else {
        margin(edge) - PROBE_MM
    };
    let overhang = overhang(&cut.points, &seam, depth, side);
    Some(Corner {
        angle,
        margin: margin(edge),
        beside: margin(next),
        overhang,
        across: CurveId(piece.edges[next].curve),
        waist: faces_down(here, there),
    })
}

/// What was measured of some garments.
#[derive(Default)]
struct Measured {
    ends: usize,
    /// Of those, the ends of seams that meet a zip, and how many of them have it on one piece.
    crossing: usize,
    one_sided: usize,
    waists: usize,
    /// Per garment, the largest difference at a seam and at a waist, mm.
    worst: BTreeMap<String, [f64; 2]>,
    bad: Vec<String>,
}

/// Measures the seam ends of `name` as `engine` has it, `free` as [`garment_at`] was given it;
/// `at` names the case, `most` is the largest difference allowed, mm. With a zip on the
/// garment, a seam that is not along it may be off by the difference of the margins beside it
/// too, as beside any margin the user changes.
fn measure(engine: &Engine, name: &str, at: &str, most: f64, out: &mut Measured) {
    let scene = &engine.scene().pattern;
    let names: Vec<_> = scene.seam_pieces().map(|id| id.0).collect();
    for (s, seam) in scene.seams().seams.iter().enumerate() {
        if seam.kind == SeamKind::Dart || seam.sides[1].twin {
            continue;
        }
        let zips = &scene.closures().edges;
        let crossing = !zips.is_empty() && zips.iter().all(|e| e.seam as usize != s);
        for last in [false, true] {
            let [Some(a), Some(b)] = seam
                .sides
                .map(|side| corner(engine, &side, last != side.reversed))
            else {
                continue;
            };
            out.ends += 1;
            let off = (a.overhang - b.overhang).abs();
            let waist = a.waist || b.waist;
            out.waists += usize::from(waist);
            // How much the two corners lean from square, one against the other: none
            // where the line across the seam runs on from a piece to the other.
            let lean = |c: Corner| (90.0 - c.angle).abs().to_radians();
            let kink = (lean(a) - lean(b)).abs();
            // The overhang is `w tan(45° − lean / 2)`: it changes by `w` for each
            // radian at most.
            let mut tol = MATCH_MM.max(kink * a.margin + 2.0 * PROBE_MM).min(most);
            if crossing {
                let step = (a.beside - b.beside).abs();
                out.crossing += 1;
                out.one_sided += usize::from(step > 0.0);
                tol += step;
            }
            let what = format!(
                "{name} {at} {} {}: piece {} {:.1}° {:.2} mm, piece {} {:.1}° {:.2} mm, \
                 off {off:.2}{}",
                letters(u32::try_from(s).expect("a label")).as_str(),
                if last { "end" } else { "start" },
                names[seam.sides[0].piece as usize],
                a.angle,
                a.overhang,
                names[seam.sides[1].piece as usize],
                b.angle,
                b.overhang,
                if waist { " (waist)" } else { "" }
            );
            println!("{what}");
            let slot = out.worst.entry(name.to_owned()).or_default();
            let slot = &mut slot[usize::from(waist)];
            *slot = slot.max(off);
            if off > tol {
                out.bad.push(format!("{what}, over {tol:.2}"));
            }
        }
    }
}

#[test]
fn the_cut_edges_of_a_seam_end_together_on_its_two_pieces() {
    let known = (KINKED_KNOWN.0, KINKED_KNOWN.1, KINKED_KNOWN.2);
    let mut out = Measured::default();
    for name in garments() {
        for (size, free) in SIZES.into_iter().flat_map(|s| FREE_MM.map(|f| (s, f))) {
            let engine = garment_at(&name, size, free);
            let most = if (&*name, size, free) == known {
                KINKED_KNOWN.3
            } else {
                KINKED_MM
            };
            let at = format!("{size} free {free:?}");
            measure(&engine, &name, &at, most, &mut out);
        }
    }
    let Measured {
        ends,
        waists,
        worst,
        bad,
        ..
    } = out;
    println!("{ends} ends; worst per garment [seams, waists]: {worst:.2?}");
    assert!(ends > 300, "{ends} ends measured");
    assert!(waists >= 84, "{waists} ends of a waist measured");
    assert!(bad.is_empty(), "{} ends:\n{}", bad.len(), bad.join("\n"));
}

/// A zip along each sewn line in turn: along it the cut edges end together, and at the seams it
/// meets they are off by no more than the margins beside them differ (15 mm on the piece that
/// has the zip, 10 on the one that has not).
#[test]
fn the_cut_edges_beside_a_zip_are_off_by_its_margin_at_most() {
    let mut out = Measured::default();
    let mut zips = 0;
    for name in garments() {
        for size in SIZES {
            let mut engine = garment_at(&name, size, None);
            let mut lines: Vec<u32> = engine
                .scene()
                .pattern
                .seams()
                .seams
                .iter()
                .filter(|s| s.kind == SeamKind::Join && !s.sides[1].twin)
                .map(|s| s.curve)
                .collect();
            lines.dedup();
            for curve in lines {
                let zip = |on: bool| Command::Edit {
                    edit: Edit::SetClosure {
                        curve: CurveId(curve),
                        closure: on.then_some(Closure {
                            from: ClosureFrom::Start,
                            mm: None,
                            kind: ClosureKind::Zip,
                        }),
                    },
                    gesture: None,
                };
                engine.submit(zip(true));
                engine.settle();
                if !engine.scene().pattern.closures().edges.is_empty() {
                    zips += 1;
                    let at = format!("{size} zip {curve}");
                    measure(&engine, &name, &at, ZIP_KINKED_MM, &mut out);
                }
                engine.submit(zip(false));
            }
        }
    }
    let Measured {
        ends,
        crossing,
        one_sided,
        worst,
        bad,
        ..
    } = out;
    println!("{ends} ends; worst per garment [seams, waists]: {worst:.2?}");
    println!("{crossing} at a seam that meets a zip, {one_sided} with it on one piece");
    assert!(zips > 100, "{zips} zips");
    assert!(crossing - one_sided > 100, "{crossing} {one_sided}");
    assert!(one_sided > 50, "{one_sided}");
    assert!(bad.is_empty(), "{} ends:\n{}", bad.len(), bad.join("\n"));
}

/// The armhole of the bodice on the fold, a curve of its document.
const ARMHOLE: CurveId = CurveId(2);

/// The front and the back of the bodice on the fold are cut alike at the armhole, at the nine
/// sizes: where the shoulder and the side meet it, the cut edges of the two pieces end within
/// [`MATCH_MM`]. Measured: 0.72 mm at most at the shoulder (size 40), 0.79 at the side (54), and
/// 0.21 and 0.68 at 50. What is left is the limit of D152: the armhole has an angle of a few
/// degrees on the seam.
#[test]
fn the_armhole_of_the_folded_bodice_is_cut_alike_on_its_two_pieces() {
    let mut bad = Vec::new();
    for size in (38..=54).step_by(2) {
        let engine = garment_at("corpetto-piega", size, None);
        let mut ends = 0;
        for seam in &engine.scene().pattern.seams().seams {
            if seam.kind == SeamKind::Dart || seam.sides[1].twin {
                continue;
            }
            for last in [false, true] {
                let corners = seam
                    .sides
                    .map(|side| corner(&engine, &side, last != side.reversed));
                let [Some(a), Some(b)] = corners else {
                    continue;
                };
                if a.across != ARMHOLE || b.across != ARMHOLE {
                    continue;
                }
                ends += 1;
                let off = (a.overhang - b.overhang).abs();
                println!(
                    "size {size}: {:.2} and {:.2} mm, off {off:.2}",
                    a.overhang, b.overhang
                );
                if off >= MATCH_MM {
                    bad.push(format!("size {size}: off {off:.2} mm, {a:?} {b:?}"));
                }
            }
        }
        assert_eq!(ends, 2, "size {size}: the shoulder and the side");
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
