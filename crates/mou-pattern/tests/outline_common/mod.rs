//! What holds for every outline (M2-T16), checked from outside with code of
//! its own: used by the tests of `mou-pattern` on made-up pieces and by
//! `crates/mou-core/tests/outline_golden.rs` on the reference garments.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::flatten::FlatPiece;
use mou_pattern::outline::{
    Contact, LENGTH_TOL_MM, LIP_PAIR_TOL_MM, PatternPiece, SIMPLIFY_TOL_MM, WELD_LENGTH_TOL_MM,
    WELD_MM,
};
use mou_pattern::piece::{PieceMesh, RimKind};

/// What an outline did to a rim.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    /// Points of the rim and of the outline (the closing point apart).
    pub rim: usize,
    pub points: usize,
    /// Farthest a dropped point is from the outline, mm.
    pub moved_mm: f64,
    /// Largest difference between a stretch of the outline and the same
    /// stretch of the rim as given, mm (signed: outline minus rim).
    pub length_mm: f64,
    /// Largest difference between the two lips of a dart, before and after.
    pub lips_before_mm: f64,
    pub lips_after_mm: f64,
    pub welds: usize,
}

/// The rim of the flattening in the frame of the outline, without welds.
pub fn rim_on_table(mesh: &PieceMesh, flat: &FlatPiece) -> Vec<DVec2> {
    let rim: Vec<DVec2> = mesh.rim.iter().map(|&v| flat.uv[v as usize]).collect();
    let left = rim.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let top = rim.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    rim.iter()
        .map(|p| DVec2::new(p.x - left, top - p.y))
        .collect()
}

pub fn distance_to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + t * ab)
}

/// Distance from `p` to the closed polyline `points`.
pub fn distance_to_outline(points: &[DVec2], p: DVec2) -> f64 {
    points
        .windows(2)
        .map(|w| distance_to_segment(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

/// Whether `p` is inside the closed polyline `points` (even–odd).
pub fn inside(points: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y <= p.y) != (b.y <= p.y) {
            let left = orient2d(a, b, p) > 0.0;
            if left == (b.y > a.y) {
                odd = !odd;
            }
        }
    }
    odd
}

pub fn polyline_length(points: &[DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    let opposite = |p: f64, q: f64| (p > 0.0 && q < 0.0) || (p < 0.0 && q > 0.0);
    let within = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (opposite(o1, o2) && opposite(o3, o4))
        || (o1 == 0.0 && within(a, b, c))
        || (o2 == 0.0 && within(a, b, d))
        || (o3 == 0.0 && within(c, d, a))
        || (o4 == 0.0 && within(c, d, b))
}

/// The pairs of segments of the closed polyline that have a point in
/// common, neighbours apart: every pair tried.
pub fn meetings(points: &[DVec2]) -> Vec<[usize; 2]> {
    let n = points.len() - 1;
    let mut found = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            if j - i == 1 || j - i == n - 1 {
                continue;
            }
            if segments_meet(points[i], points[i + 1], points[j], points[j + 1]) {
                found.push([i, j]);
            }
        }
    }
    found
}

/// Checks everything the outline `piece` of `mesh` flattened as `flat`
/// promises, unless it says [`Contact::Crossing`], for which only the
/// structure and the lengths are checked. Panics with `what` otherwise.
#[allow(clippy::too_many_lines)]
pub fn check(what: &str, mesh: &PieceMesh, flat: &FlatPiece, piece: &PatternPiece) -> Stats {
    let rim = rim_on_table(mesh, flat);
    let count = rim.len();
    let points = &piece.points;
    let n = points.len() - 1;
    let mut stats = Stats {
        rim: count,
        points: n,
        welds: piece.welds.len(),
        ..Stats::default()
    };

    // Closed, finite, in its box, which starts at the origin.
    assert!(n >= 3, "{what}: {n} points");
    assert!(points.iter().all(|p| p.is_finite()), "{what}");
    assert_eq!(points[0], points[n], "{what}: not closed");
    let low = points.iter().fold(DVec2::INFINITY, |m, p| m.min(*p));
    let high = points.iter().fold(DVec2::NEG_INFINITY, |m, p| m.max(*p));
    assert_eq!(piece.bbox, [DVec2::ZERO, high], "{what}");
    assert_eq!(low, DVec2::ZERO, "{what}");
    let rim_high = rim.iter().fold(DVec2::NEG_INFINITY, |m, p| m.max(*p));
    assert!(
        high.distance(rim_high) <= WELD_MM,
        "{what}: the box of the rim"
    );

    // The points are rim vertices, in order; none moved, the welded ones
    // by half the weld at most.
    assert_eq!(piece.rim_at.len(), points.len(), "{what}");
    assert_eq!(
        (piece.rim_at[0], piece.rim_at[n] as usize),
        (0, count),
        "{what}"
    );
    assert!(piece.rim_at.windows(2).all(|w| w[0] < w[1]), "{what}");
    let welded = |q: usize| piece.welds.iter().any(|w| w.contains(&(q as u32)));
    for q in 0..n {
        let off = points[q].distance(rim[piece.rim_at[q] as usize]);
        let allowed = if welded(q) {
            0.5 * WELD_MM + 1e-9
        } else {
            1e-9
        };
        assert!(off <= allowed, "{what}: point {q} moved by {off}");
    }
    for w in &piece.welds {
        assert!(w[0] < w[1] && (w[1] as usize) < n, "{what}: {w:?}");
        assert_eq!(points[w[0] as usize], points[w[1] as usize], "{what}");
    }
    assert!(piece.welds.windows(2).all(|w| w[0][0] < w[1][0]), "{what}");

    // One edge per rim arc, one after the other, sharing their ends, which
    // are the ends of the arcs.
    assert_eq!(piece.edges.len(), mesh.rim_arcs.len(), "{what}");
    let mut at = 0;
    for (i, (edge, arc)) in piece.edges.iter().zip(&mesh.rim_arcs).enumerate() {
        assert_eq!(
            (edge.arc, edge.curve, edge.kind),
            (arc.arc, arc.curve, arc.kind),
            "{what}"
        );
        assert_eq!(edge.line.start, at, "{what}: edge {i}");
        assert!(edge.line.len() >= 2, "{what}: edge {i}");
        at = edge.line.end - 1;
        assert_eq!(
            piece.rim_at[edge.line.start as usize], arc.rim.start,
            "{what}"
        );
        assert_eq!(piece.rim_at[at as usize], arc.rim.end, "{what}");
        assert_eq!(piece.edge_points(i).len(), edge.line.len(), "{what}");
    }
    assert_eq!(at as usize, n, "{what}");

    // No dropped point is far from the segment that replaces it.
    for q in 0..n {
        let (from, to) = (piece.rim_at[q] as usize, piece.rim_at[q + 1] as usize);
        for dropped in &rim[from + 1..to] {
            let d = distance_to_segment(*dropped, points[q], points[q + 1]);
            stats.moved_mm = stats.moved_mm.max(d);
        }
    }
    assert!(
        stats.moved_mm <= SIMPLIFY_TOL_MM + 0.5 * WELD_MM,
        "{what}: a point {} mm away",
        stats.moved_mm
    );

    // Lengths: what is said is what is drawn, and it is the length of the
    // rim, a little less.
    let mut lips: Vec<(u32, f64, f64)> = Vec::new();
    for (i, edge) in piece.edges.iter().enumerate() {
        let drawn = polyline_length(piece.edge_points(i));
        assert!((edge.len_mm - drawn).abs() < 1e-9, "{what}: edge {i}");
        let before = mesh.arc_length_2d(i, &flat.uv);
        let off = edge.len_mm - before;
        if off.abs() > stats.length_mm.abs() {
            stats.length_mm = off;
        }
        assert!(
            (-(LENGTH_TOL_MM + WELD_LENGTH_TOL_MM + 1e-9)..=WELD_LENGTH_TOL_MM + 1e-9)
                .contains(&off),
            "{what}: edge {i} changed by {off} mm"
        );
        assert!(
            off.abs() <= 0.05 + 1e-9,
            "{what}: edge {i} changed by {off} mm"
        );
        if edge.kind == RimKind::Dart {
            lips.push((edge.arc, before, edge.len_mm));
        }
    }
    // The two lips of a dart: the same points kept, the same length lost.
    for (i, edge) in piece.edges.iter().enumerate() {
        let Some(j) = mesh.dart_mate(i).filter(|&j| j > i) else {
            continue;
        };
        let other = &piece.edges[j];
        assert_eq!(
            edge.line.len(),
            other.line.len(),
            "{what}: lips {i} and {j}"
        );
        let base = mesh.rim_arcs[i].rim.end + mesh.rim_arcs[j].rim.start;
        for (a, b) in edge.line.clone().zip(other.line.clone().rev()) {
            assert_eq!(
                piece.rim_at[a as usize] + piece.rim_at[b as usize],
                base,
                "{what}: lips {i} and {j}"
            );
        }
        let before = (mesh.arc_length_2d(i, &flat.uv) - mesh.arc_length_2d(j, &flat.uv)).abs();
        let after = (edge.len_mm - other.len_mm).abs();
        stats.lips_before_mm = stats.lips_before_mm.max(before);
        stats.lips_after_mm = stats.lips_after_mm.max(after);
        assert!(
            after <= before + LIP_PAIR_TOL_MM + 2.0 * WELD_LENGTH_TOL_MM,
            "{what}: lips {before} mm apart in length before, {after} after"
        );
    }

    // The right way up: counter-clockwise on the table, which with y down
    // is a negative shoelace sum.
    assert!(piece.signed_area() < 0.0, "{what}: {}", piece.signed_area());

    if piece.contact == Contact::Crossing {
        return stats;
    }

    // Simple, or touching itself only at the welds.
    let met = meetings(points);
    if piece.contact == Contact::None {
        assert!(piece.welds.is_empty(), "{what}");
        assert!(met.is_empty(), "{what}: {met:?}");
    } else {
        assert!(!piece.welds.is_empty(), "{what}");
        for [i, j] in met {
            let shares_weld = [i, (i + 1) % n].iter().any(|&p| {
                [j, (j + 1) % n]
                    .iter()
                    .any(|&r| piece.welds.contains(&[p.min(r) as u32, p.max(r) as u32]))
            });
            assert!(shares_weld, "{what}: segments {i} and {j} meet");
        }
    }
    for q in 0..n {
        assert_ne!(points[q], points[q + 1], "{what}: a segment with no length");
    }

    // The label is inside, as far from the outline as it says; the grain
    // is a vertical line inside, pointing up.
    assert!(inside(points, piece.label_at), "{what}: label outside");
    let room = distance_to_outline(points, piece.label_at);
    assert!((room - piece.label_room_mm).abs() < 1e-9, "{what}");
    assert!(room > 0.0, "{what}");
    let [tail, head] = piece.grain;
    assert_eq!(tail.x, head.x, "{what}");
    assert!(tail.y > head.y, "{what}: grain {:?}", piece.grain);
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        assert!(inside(points, tail.lerp(head, t)), "{what}: grain outside");
    }
    assert!(
        (tail.x - piece.label_at.x).abs() <= piece.label_room_mm,
        "{what}"
    );
    stats
}
