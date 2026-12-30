//! What holds for every opened piece (M3-T21), shared by the tests of
//! `mou-pattern` (`tests/spread.rs`) and by those of the reference garments
//! in `mou-core` (`tests/spread_golden.rs`), which include this by path
//! next to `allowance_common`.

#![allow(dead_code, clippy::float_cmp)]

use glam::DVec2;
use mou_pattern::hem::{HemWorkspace, contact_of, prolonged_mm};
use mou_pattern::outline::{CentreKind, Contact, PatternPiece, fold_line};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{Rigid, Spread, spread_edges};

use crate::allowance_common::{distance_to_line, inside, is_simple};

/// What the rounding may do to a length of a metre, mm.
pub const ROUNDING_MM: f64 = 1e-9;

/// Length of the polyline `points`.
pub fn length(points: &[DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Whether the points `a` and `b` are the same figure, moved: the same
/// distances between every two of them.
pub fn congruent(a: &[DVec2], b: &[DVec2]) -> bool {
    a.len() == b.len()
        && (0..a.len()).all(|i| {
            (i + 1..a.len())
                .all(|j| (a[i].distance(a[j]) - b[i].distance(b[j])).abs() < ROUNDING_MM)
        })
}

/// The edges of a dart of `piece`, or along a centre: what an opening
/// never bends.
pub fn stiff(piece: &PatternPiece, rigid: Rigid<'_>, e: usize) -> bool {
    piece.edges[e].kind == RimKind::Dart
        || rigid.centre.get(e).copied().flatten().is_some()
        || rigid
            .legs
            .iter()
            .any(|pair| pair[0] as usize == e || pair[1] as usize == e)
}

/// What holds for every opened piece, against the piece it was.
#[allow(clippy::too_many_lines)]
pub fn check(
    what: &str,
    before: &PatternPiece,
    after: &PatternPiece,
    curve: u32,
    ratio: f64,
    rigid: Rigid<'_>,
    done: Spread,
) {
    let points = &after.points;
    assert_eq!(points.first(), points.last(), "{what}: not closed");
    assert_eq!(after.rim_at.len(), points.len(), "{what}");
    assert!(after.rim_at.windows(2).all(|w| w[0] <= w[1]), "{what}: rim");
    assert_eq!(after.rim_at.first(), before.rim_at.first(), "{what}");
    assert_eq!(after.rim_at.last(), before.rim_at.last(), "{what}");
    assert_eq!(after.edges.len(), before.edges.len(), "{what}: edges");
    let mut open = Vec::new();
    spread_edges(before, curve, rigid, &mut open);
    let mut again = Vec::new();
    spread_edges(after, curve, rigid, &mut again);
    assert_eq!(open, again, "{what}: the edges that open, read afterwards");
    let mut at = 0;
    let mut added = 0.0;
    for (e, (edge, was)) in after.edges.iter().zip(&before.edges).enumerate() {
        assert_eq!(
            (edge.arc, edge.curve, edge.kind),
            (was.arc, was.curve, was.kind)
        );
        assert_eq!(edge.line.start, at, "{what}: edge {e} does not follow");
        assert!(edge.line.end >= edge.line.start + 2, "{what}: edge {e}");
        at = edge.line.end - 1;
        let (now, then) = (after.edge_points(e), before.edge_points(e));
        if open[e] {
            // What is measured is what is printed, and it is the ratio.
            assert_eq!(edge.len_mm, length(now), "{what}: edge {e} measured");
            assert!(
                (edge.len_mm - ratio * was.len_mm).abs() < ROUNDING_MM * (1.0 + was.len_mm),
                "{what}: edge {e} of {} is {} at {ratio}",
                was.len_mm,
                edge.len_mm
            );
            added += edge.len_mm - was.len_mm;
        } else {
            // To the bit as it is stored, to the rounding as it is drawn.
            assert_eq!(
                edge.len_mm.to_bits(),
                was.len_mm.to_bits(),
                "{what}: edge {e}"
            );
            assert!(
                (length(now) - length(then)).abs() < ROUNDING_MM,
                "{what}: edge {e} was {} and is {}",
                length(then),
                length(now)
            );
        }
        if stiff(before, rigid, e) {
            assert!(congruent(now, then), "{what}: edge {e} was bent");
        }
        // The first two points and the last two share a rim vertex only
        // where they did.
        let rim = |piece: &PatternPiece, e: usize| {
            let line = &piece.edges[e].line;
            let r = &piece.rim_at[line.start as usize..line.end as usize];
            (r[0] == r[1], r[r.len() - 2] == r[r.len() - 1], r.len())
        };
        let (lead, tail, count) = rim(after, e);
        let (was_lead, was_tail, _) = rim(before, e);
        // An edge of a single step of the rim has no vertex to give to a
        // point added on it but those of its ends: it cannot tell.
        let single =
            before.rim_at[was.line.start as usize] + 1 == before.rim_at[was.line.end as usize - 1];
        if count > 2 && !single {
            assert_eq!(
                (lead, tail),
                (was_lead, was_tail),
                "{what}: the ends of edge {e}"
            );
            if !open[e] {
                assert_eq!(
                    prolonged_mm(after, e).map(|mm| (mm * 1e6).round()),
                    prolonged_mm(before, e).map(|mm| (mm * 1e6).round()),
                    "{what}: the prolongations of edge {e}"
                );
            }
        }
    }
    assert_eq!(at as usize, points.len() - 1, "{what}: edges do not cover");
    assert!((done.added_mm - added).abs() < 1e-6, "{what}: added");
    assert!(done.slits > 0 && done.turn_deg > 0.0, "{what}: {done:?}");
    let low = points.iter().copied().reduce(DVec2::min).expect("points");
    let high = points.iter().copied().reduce(DVec2::max).expect("points");
    assert_eq!(after.bbox, [low, high], "{what}: box");
    assert!(after.signed_area() < 0.0, "{what}: the wrong way round");
    // The whole of a dart moves as one.
    let darts: Vec<usize> = (0..before.edges.len())
        .filter(|&e| before.edges[e].kind == RimKind::Dart)
        .collect();
    for pair in darts.windows(2).filter(|pair| pair[0] + 1 == pair[1]) {
        let both = |piece: &PatternPiece| {
            let (a, b) = (&piece.edges[pair[0]].line, &piece.edges[pair[1]].line);
            piece.points[a.start as usize..b.end as usize].to_vec()
        };
        assert!(congruent(&both(after), &both(before)), "{what}: a dart");
    }
    // It does not touch itself, but at its welds.
    assert_eq!(
        contact_of(after, &mut HemWorkspace::new()),
        after.contact,
        "{what}"
    );
    assert_ne!(after.contact, Contact::Crossing, "{what}");
    assert_eq!(after.welds.len(), before.welds.len(), "{what}: welds");
    for weld in &after.welds {
        assert!(weld[0] < weld[1], "{what}");
        assert_eq!(points[weld[0] as usize], points[weld[1] as usize], "{what}");
    }
    assert!(after.welds.windows(2).all(|w| w[0] < w[1]), "{what}");
    if after.welds.is_empty() {
        assert!(is_simple(points), "{what}: not simple");
    }
    // The fold is the line it was, bit for bit, and the piece beside it.
    if let Ok(Some(fold)) = fold_line(before, rigid.centre) {
        assert_eq!(
            fold_line(after, rigid.centre).map(|f| f.map(|f| f.ends)),
            Ok(Some(fold.ends))
        );
        for e in 0..before.edges.len() {
            if rigid.centre[e] == Some(CentreKind::Fold) {
                assert_eq!(
                    after.edge_points(e),
                    before.edge_points(e),
                    "{what}: the fold"
                );
            }
        }
    }
    // The label is in the piece with the room it says, the grain upright
    // and in the piece. It goes with the part it is on, and an opened edge
    // is redrawn from the middle of each part to the middle of the next:
    // across what a part had of the edge, no deeper than half the longest
    // of those segments. A label with less room than that may be left
    // out, and then it has none.
    let redrawn = (0..after.edges.len())
        .filter(|&e| open[e])
        .flat_map(|e| after.edge_points(e).windows(2))
        .map(|w| w[0].distance(w[1]))
        .fold(0.0, f64::max);
    let was_in = before.label_room_mm > 0.0 && inside(&before.points, before.label_at);
    if was_in && !inside(points, after.label_at) {
        assert!(
            before.label_room_mm <= 0.5 * redrawn,
            "{what}: the label is out, with {} mm of room and segments of {redrawn}",
            before.label_room_mm
        );
        assert_eq!(after.label_room_mm, 0.0, "{what}: room outside");
    } else if was_in {
        let room = distance_to_line(points, after.label_at);
        assert!((after.label_room_mm - room).abs() < 1e-9, "{what}: room");
        let [from, to] = after.grain;
        assert_eq!(from.x, to.x, "{what}: the grain is not upright");
        assert!(from.y >= to.y, "{what}: the grain points down");
        for k in 0..=8 {
            let p = from.lerp(to, f64::from(k) / 8.0);
            assert!(
                inside(points, p) || distance_to_line(points, p) < 1e-6,
                "{what}: the grain leaves the piece at {p}"
            );
        }
    }
}
