//! What holds for every cutting line (M2-T22), checked from outside with
//! code of its own: used by the tests of `mou-pattern` on made-up pieces
//! and by `crates/mou-core/tests/allowance_golden.rs` on the reference
//! garments.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    clippy::many_single_char_names
)]

use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::allowance::{ALLOWANCE_MAX_MM, ALLOWANCE_MIN_MM, CutLine, MITER_LIMIT};
use mou_pattern::outline::{Contact, PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;

/// A point of the cutting line that is not at a corner is at the margin of
/// its edge to within this, mm (the criterion of the task).
pub const MARGIN_TOL_MM: f64 = 0.05;

/// The cutting line is on a grid: what is exact in the plane holds to this
/// on it, mm.
pub const GRID_TOL_MM: f64 = 1e-4;

/// A joint where the outline turns by more than this, degrees, is a corner
/// for the check of the margins: a mitre of 10° is 0.4% farther from its
/// corner than the margin.
pub const CORNER_DEG: f64 = 10.0;

pub const SEAM: RimKind = RimKind::Seam { region: 0 };

/// A piece made by hand: its outline (open, counter-clockwise as seen on
/// the table, so clockwise in the numbers) and its edges, each a number of
/// segments and a kind, from the first point.
pub fn piece_of(points: &[DVec2], edges: &[(usize, RimKind)]) -> PatternPiece {
    let mut closed = points.to_vec();
    closed.push(points[0]);
    let mut at = 0;
    let edges: Vec<PatternEdge> = edges
        .iter()
        .enumerate()
        .map(|(k, &(segments, kind))| {
            let line = at as u32..(at + segments + 1) as u32;
            let len_mm = closed[at..=at + segments]
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum();
            at += segments;
            PatternEdge {
                arc: k as u32,
                curve: k as u32,
                kind,
                line,
                len_mm,
            }
        })
        .collect();
    assert_eq!(at, points.len(), "the edges cover the outline");
    let low = closed.iter().copied().reduce(DVec2::min).expect("points");
    let high = closed.iter().copied().reduce(DVec2::max).expect("points");
    PatternPiece {
        rim_at: (0..closed.len() as u32).collect(),
        points: closed,
        edges,
        bbox: [low, high],
        grain: [0.5 * (low + high); 2],
        label_at: 0.5 * (low + high),
        label_room_mm: 0.0,
        contact: Contact::None,
        welds: Vec::new(),
    }
}

pub fn distance_to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let length = ab.length_squared();
    let t = if length > 0.0 {
        ((p - a).dot(ab) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + t * ab)
}

/// Distance from `p` to the closed polyline `points`.
pub fn distance_to_line(points: &[DVec2], p: DVec2) -> f64 {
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

/// Area inside the closed polyline, mm².
pub fn area(points: &[DVec2]) -> f64 {
    0.5 * points
        .windows(2)
        .map(|w| w[0].perp_dot(w[1]))
        .sum::<f64>()
        .abs()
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

/// Whether the closed polyline is a simple polygon: every pair of segments
/// tried; neighbours share their end and must not fold back.
pub fn is_simple(points: &[DVec2]) -> bool {
    let n = points.len() - 1;
    if n < 3 || points[0] != points[n] {
        return false;
    }
    for i in 0..n {
        let (a, b) = (points[i], points[i + 1]);
        if a == b {
            return false;
        }
        // The next segment must not come back along this one.
        let next = points[(i + 2) % n];
        if orient2d(a, b, next) == 0.0 && (a - b).dot(next - b) > 0.0 {
            return false;
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_meet(a, b, points[j], points[j + 1]) {
                return false;
            }
        }
    }
    true
}

/// A segment of the outline with the mouths of the darts closed.
#[derive(Debug, Clone, Copy)]
pub struct Side {
    pub from: DVec2,
    pub to: DVec2,
    /// The margin asked for; zero on the chord of a mouth.
    pub width: f64,
    /// Whether it is the chord that closes the mouth of a dart.
    pub chord: bool,
    /// How far its edge is from one the piece is above: the angle between
    /// the outward normal of the chord of the edge and straight down the
    /// table, degrees; 180 for the chord of a mouth.
    pub tilt: f64,
}

impl Side {
    /// Height of `p` above the line of the segment, away from the piece,
    /// and where its foot is along the segment, mm.
    pub fn above(&self, p: DVec2) -> (f64, f64) {
        let dir = (self.to - self.from).normalize();
        let out = DVec2::new(-dir.y, dir.x);
        ((p - self.from).dot(out), (p - self.from).dot(dir))
    }

    pub fn len(&self) -> f64 {
        self.from.distance(self.to)
    }
}

/// The margin that is used for the margin asked for.
pub fn used(width: f64) -> f64 {
    if width.is_nan() || width < ALLOWANCE_MIN_MM {
        0.0
    } else {
        width.min(ALLOWANCE_MAX_MM)
    }
}

/// The outline of the piece with every dart replaced by the chord of its
/// mouth, as segments with their margins.
pub fn sides(piece: &PatternPiece, widths: &[f64]) -> Vec<Side> {
    let count = piece.edges.len();
    let first = piece
        .edges
        .iter()
        .position(|edge| edge.kind != RimKind::Dart)
        .expect("an edge that is not a lip");
    let mut sides: Vec<Side> = Vec::new();
    let mut k = 0;
    while k < count {
        let e = (first + k) % count;
        let edge = &piece.edges[e];
        if edge.kind == RimKind::Dart {
            let mut last = e;
            while piece.edges[(last + 1) % count].kind == RimKind::Dart {
                last = (last + 1) % count;
                k += 1;
            }
            let from = piece.points[edge.line.start as usize];
            let to = piece.points[piece.edges[last].line.end as usize - 1];
            if from != to {
                sides.push(Side {
                    from,
                    to,
                    width: 0.0,
                    chord: true,
                    tilt: 180.0,
                });
            }
        } else {
            // The outline runs counter-clockwise as seen on the table: an
            // edge that runs towards +x has the piece above it.
            let points = piece.edge_points(e);
            let across = points[points.len() - 1] - points[0];
            let tilt = (across.x / across.length()).acos().to_degrees();
            for w in points.windows(2) {
                if w[0] != w[1] {
                    sides.push(Side {
                        from: w[0],
                        to: w[1],
                        width: used(widths[e]),
                        chord: false,
                        tilt,
                    });
                }
            }
        }
        k += 1;
    }
    sides
}

/// The same outline as a closed polyline.
pub fn ring(sides: &[Side]) -> Vec<DVec2> {
    let mut ring: Vec<DVec2> = sides.iter().map(|side| side.from).collect();
    ring.push(sides[0].from);
    ring
}

/// What a cutting line did.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    /// Points of the cutting line, the closing one apart.
    pub points: usize,
    /// Points tried along it, and how many of them are not at a corner.
    pub samples: usize,
    pub plain: usize,
    /// Among those: the largest difference between the height above the
    /// nearest segment of the outline and its margin, mm.
    pub off_mm: f64,
    /// The farthest a point of the cutting line is from the outline, in
    /// margins of the widest edge.
    pub reach: f64,
    /// Area between the cutting line and the outline, mm².
    pub added_mm2: f64,
}

/// Checks everything a cutting line promises for the piece and the margins
/// it was made from. Panics with `what` otherwise.
///
/// - Closed, a simple polygon, wound as the outline, its box right.
/// - The outline, with the darts closed, is inside it or on it.
/// - No point of it is nearer to the outline than the narrowest margin, or
///   farther than the limit of the mitres allows; near the mouth of a dart
///   (a cap may dip), and where a wide margin is cut along the line of a
///   narrow one, the first does not hold.
/// - The corner of a hem (a convex joint of 30° or more between an edge
///   the piece is above, with a margin, and another) is a corner whatever
///   the widths: what the line does there is checked by folding it, in the
///   tests of the hems.
/// - Away from the corners (joints that turn by more than [`CORNER_DEG`],
///   joints between different margins, mouths of darts), a point of it is
///   on the line of the margin of an edge, to [`MARGIN_TOL_MM`], and not
///   inside the margin of any other.
#[allow(clippy::too_many_lines)]
pub fn check(what: &str, piece: &PatternPiece, widths: &[f64], cut: &CutLine) -> Stats {
    let sides = sides(piece, widths);
    let ring = ring(&sides);
    let line = &cut.points;
    assert!(line.len() >= 4, "{what}: {} points", line.len());
    assert_eq!(line.first(), line.last(), "{what}: closed");
    assert!(is_simple(line), "{what}: the cutting line is not simple");
    assert!(cut.signed_area() < 0.0, "{what}: wound the wrong way");
    let low = line.iter().copied().reduce(DVec2::min).expect("points");
    let high = line.iter().copied().reduce(DVec2::max).expect("points");
    assert_eq!(cut.bbox, [low, high], "{what}: box");
    assert_eq!(cut.grain, piece.grain, "{what}: grain");

    // The piece is inside.
    for w in ring.windows(2) {
        for t in [0.0, 0.5] {
            let p = w[0].lerp(w[1], t);
            assert!(
                inside(line, p) || distance_to_line(line, p) <= GRID_TOL_MM,
                "{what}: {p} of the outline is outside the cutting line"
            );
        }
    }

    // The corners: where the margin of a point is not that of one edge.
    let n = sides.len();
    let widest = sides.iter().map(|s| s.width).fold(0.0, f64::max);
    let narrowest = sides
        .iter()
        .filter(|s| !s.chord)
        .map(|s| s.width)
        .fold(f64::INFINITY, f64::min);
    let tip = (1.0 + MITER_LIMIT * MITER_LIMIT).sqrt();
    let mut corners: Vec<(DVec2, f64)> = Vec::new();
    let mut trims: Vec<(DVec2, f64)> = Vec::new();
    let mut mouths: Vec<(DVec2, DVec2)> = Vec::new();
    let widest_mouth = sides
        .iter()
        .filter(|s| s.chord)
        .map(Side::len)
        .fold(0.0, f64::max);
    for i in 0..n {
        let (a, b) = (sides[(i + n - 1) % n], sides[i]);
        let turn = (a.to - a.from).angle_to(b.to - b.from).abs().to_degrees();
        let wide = a.width.max(b.width);
        // A wide margin cut along the line of a narrow one, which may go
        // on to cut what is next to it.
        let cos = turn.to_radians().cos();
        let lopsided = a.width.min(b.width) < wide * cos;
        if !a.chord && !b.chord && turn >= 30.0 && lopsided {
            trims.push((b.from, 2.0 * wide + 1.0));
        }
        let convex = orient2d(a.from, b.from, b.to) < 0.0;
        // The one that faces down, within 60°, and 15° more than the other.
        let (hem, side) = if a.tilt < b.tilt { (a, b) } else { (b, a) };
        let turned_up = hem.tilt <= 60.0 && side.tilt - hem.tilt >= 15.0 && hem.width > 0.0;
        if !a.chord && !b.chord && turn >= 30.0 && convex && turned_up {
            // The corner of a hem: the line of the other edge mirrored
            // about the hem, as far as the mirrored line of an edge that
            // leans 40° goes.
            corners.push((b.from, tip * wide + 1.0));
        } else if a.chord || b.chord {
            corners.push((b.from, tip * widest + 1.0));
        } else if turn > CORNER_DEG {
            // A mitre, cut square or not; a wide margin cut along the line
            // of a narrow one, for as long as the two lines take to meet.
            corners.push((b.from, tip * wide + 1.0));
        } else if a.width != b.width {
            // A step.
            corners.push((b.from, 1.2 * wide + 1.0));
        }
        if b.chord {
            mouths.push((b.from, b.to));
        }
    }

    let mut stats = Stats {
        points: line.len() - 1,
        added_mm2: area(line) - area(&ring),
        ..Stats::default()
    };
    for w in line.windows(2) {
        for t in [0.0, 0.25, 0.5, 0.75] {
            let p = w[0].lerp(w[1], t);
            stats.samples += 1;
            let distance = sides
                .iter()
                .map(|s| distance_to_segment(p, s.from, s.to))
                .fold(f64::INFINITY, f64::min);
            assert!(
                !inside(&ring, p) || distance <= GRID_TOL_MM,
                "{what}: {p} of the cutting line is inside the piece"
            );
            let at_mouth = mouths.iter().any(|&(from, to)| {
                distance_to_segment(p, from, to) <= tip * widest + from.distance(to)
            });
            let cap = if at_mouth { widest_mouth } else { 0.0 };
            assert!(
                distance <= tip * widest + cap + GRID_TOL_MM,
                "{what}: {p} is {distance} mm from the outline, margins up to {widest}"
            );
            stats.reach = stats.reach.max(distance / widest.max(1e-9));
            let trimmed = trims.iter().any(|&(at, r)| p.distance(at) <= r);
            assert!(
                at_mouth || trimmed || distance >= narrowest - GRID_TOL_MM,
                "{what}: {p} is {distance} mm from the outline, margins from {narrowest}"
            );
            if at_mouth || corners.iter().any(|&(at, r)| p.distance(at) <= r) {
                continue;
            }
            stats.plain += 1;
            // On the line of the margin of one edge, within what a mitre
            // adds to its ends.
            let off = sides
                .iter()
                .filter(|side| !side.chord)
                .filter_map(|side| {
                    let (height, along) = side.above(p);
                    let slack = tip * side.width + 1.0;
                    (along >= -slack && along <= side.len() + slack)
                        .then_some((height - side.width).abs())
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                off <= MARGIN_TOL_MM,
                "{what}: {p} is on the margin of no edge: {off} mm off the nearest"
            );
            stats.off_mm = stats.off_mm.max(off);
            // And not inside the margin of any other.
            for other in &sides {
                let (height, along) = other.above(p);
                assert!(
                    !(along > 0.0 && along < other.len())
                        || height < -GRID_TOL_MM
                        || height >= other.width - MARGIN_TOL_MM,
                    "{what}: {p} is {height} mm above an edge with a margin of {}",
                    other.width
                );
            }
        }
    }
    stats
}

/// The width of the slivers that seal two shapes of the union where they
/// only touch (`SEAL_MM` in `allowance.rs`, which is private), mm.
pub const SEAL_MM: f64 = 1.0 / 1024.0;

/// The cutting line of a half, opened, and that of the whole are unions of
/// the same shapes, but for the slivers that seal them where a margin is cut
/// along the line of another: those are not in the same places (the half
/// has, as one shape, the image of a strip already cut; the whole has the
/// strip, its neighbour and a sliver over the edge between them). A sliver
/// lies over an edge and reaches [`SEAL_MM`] to each side of it, so each
/// **line** of the one is a line of the other moved across itself by no
/// more than that, and by what the grid adds.
pub const OPEN_LINE_TOL_MM: f64 = SEAL_MM + GRID_TOL_MM;

/// A **corner** is where two such lines meet, and moves farther than they
/// do. With `n₁`, `n₂` the unit normals of the two lines, moved by `d₁` and
/// `d₂`, the corner moves by the `x` with `x·n₁ = d₁`, `x·n₂ = d₂`:
///
/// `|x| = √(d₁² + d₂² − 2 d₁ d₂ cos τ) / sin τ ≤ (d₁ + d₂) / sin τ`
///
/// with `τ` the turn at the corner: the edge of a margin that leaves the
/// line of another at 15° under a sliver of a micron leaves it 4 microns
/// farther on. So a corner is within this, mm, over the sine of its turn,
/// and no fixed length will do for all of them.
pub const OPEN_CORNER_TOL_MM: f64 = 2.0 * SEAL_MM + GRID_TOL_MM;

/// How far the point at `t` of the segment from `line[k]` of the closed
/// polyline `line`, the cutting line of a half, may be from the cutting
/// line of the whole, mm: see [`OPEN_CORNER_TOL_MM`]. A point that is not a
/// corner is as near as its line ([`OPEN_LINE_TOL_MM`]) if it is farther
/// from the two corners of its segment than they may have moved, as near as
/// they are if not.
pub fn open_tol(line: &[DVec2], k: usize, t: f64) -> f64 {
    let ring = line.len() - 1;
    let corner = |k: usize| {
        let (a, b, c) = (
            line[(k + ring - 1) % ring],
            line[k % ring],
            line[(k + 1) % ring],
        );
        let sin = (b - a).normalize().perp_dot((c - b).normalize()).abs();
        OPEN_CORNER_TOL_MM / sin
    };
    let (first, last) = (corner(k), corner(k + 1));
    let length = line[k].distance(line[k + 1]);
    if t == 0.0 {
        first
    } else if t == 1.0 {
        last
    } else if t * length >= first && (1.0 - t) * length >= last {
        OPEN_LINE_TOL_MM
    } else {
        first.max(last)
    }
}
