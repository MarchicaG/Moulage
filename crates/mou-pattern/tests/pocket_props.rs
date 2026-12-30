//! The bag of a pocket ([`pocket_bag`]) on seams made by hand: what the plan
//! asks of it (`docs/plans/M8-tasche.md`, T2) on arcs of every radius from
//! 150 mm, bending either way, walked either way and turned on the table.

mod pocket_common;

use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::{
    POCKET_DEPTH_MM, POCKET_LENGTH_TOL_MM, POCKET_ROOM_MIN_MM, POCKET_WIDTH_MM, PocketError,
    PocketInput, PocketWorkspace, pocket_bag, sewn_from_top,
};
use pocket_common::Seam;
use proptest::prelude::*;

/// The box of the bag along and across its seam may be this large, mm.
const BOX_MAX_MM: [f64; 2] = [175.0, 290.0];

fn cut(
    piece: &PatternPiece,
    span_mm: [f64; 2],
    top_first: bool,
) -> Result<PatternPiece, PocketError> {
    let mut out = PatternPiece::new();
    let input = PocketInput {
        outline: piece,
        edge: 0,
        span_mm,
        top_first,
    };
    pocket_bag(&input, &mut PocketWorkspace::new(), &mut out).map(|()| out)
}

/// How far along the polyline `line`, from its first point, `p` is, if it
/// is on it within a nanometre.
fn along(line: &[DVec2], p: DVec2) -> Option<f64> {
    let mut run = 0.0;
    for w in line.windows(2) {
        let d = w[1] - w[0];
        let part = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        if (w[0] + d * part).distance(p) < 1e-9 {
            return Some(run + d.length() * part);
        }
        run += d.length();
    }
    None
}

fn crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let apart = |x: f64, y: f64| (x > 0.0 && y > 0.0) || (x < 0.0 && y < 0.0);
    let boxes = a.max(b).cmpge(c.min(d)).all() && c.max(d).cmpge(a.min(b)).all();
    boxes
        && !apart(orient2d(a, b, c), orient2d(a, b, d))
        && !apart(orient2d(c, d, a), orient2d(c, d, b))
}

/// Everything the plan asks of a bag, on the bag `bag` of the stretch
/// `span` of edge 0 of `piece`.
fn check(piece: &PatternPiece, span: [f64; 2], top_first: bool, bag: &PatternPiece) {
    let edge = piece.edge_points(0);
    let sewn = bag.edge_points(0);
    let rest = bag.edge_points(1);
    assert_eq!(bag.edges.len(), 2);
    assert_eq!(bag.points.first(), bag.points.last());
    assert_eq!(sewn.last(), rest.first());
    assert_eq!(rest.last(), sewn.first());
    assert_eq!(bag.rim_at.len(), bag.points.len());

    // The sewn edge is the stretch: its inner points are vertices of the
    // edge, bit for bit, and it runs against the edge, between the two
    // distances asked from the top.
    let from_top = |p: DVec2| {
        let mm = along(edge, p).expect("a point of the sewn edge off the seam");
        if top_first {
            mm
        } else {
            piece.edges[0].len_mm - mm
        }
    };
    for p in &sewn[1..sewn.len() - 1] {
        assert!(edge.contains(p), "{p} is not a vertex of the seam");
    }
    let (first, last) = (from_top(sewn[0]), from_top(sewn[sewn.len() - 1]));
    let (top, bottom) = if sewn_from_top(top_first) {
        (first, last)
    } else {
        (last, first)
    };
    assert!((top - span[0]).abs() < 1e-9 && (bottom - span[1]).abs() < 1e-9);
    for w in sewn.windows(2) {
        let (a, b) = (from_top(w[0]), from_top(w[1]));
        assert_eq!(a < b, sewn_from_top(top_first));
    }
    let asked = span[1] - span[0];
    let len: f64 = sewn.windows(2).map(|w| w[0].distance(w[1])).sum();
    assert!((len - asked).abs() <= POCKET_LENGTH_TOL_MM);
    assert!((bag.edges[0].len_mm - len).abs() < 1e-9);

    // A simple polygon the right way round, decided exactly.
    let ring = &bag.points[..bag.points.len() - 1];
    let n = ring.len();
    assert!(bag.signed_area() < 0.0);
    for i in 0..n {
        assert_ne!(ring[i], ring[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let hit = crossing(ring[i], ring[(i + 1) % n], ring[j], ring[(j + 1) % n]);
            assert!(!hit, "segments {i} and {j} meet");
        }
    }

    // The bag is all on the other side of the seam from the piece: what is
    // on the left of an outline is where `orient2d` is negative, and the
    // sewn edge runs with the bag on its left, against the edge of the piece.
    let (start, end) = (sewn[0], sewn[sewn.len() - 1]);
    for p in &rest[1..rest.len() - 1] {
        assert!(
            orient2d(start, end, *p) < 0.0,
            "{p} is on the side of the piece"
        );
    }
    assert!(orient2d(start, end, bag.label_at) < 0.0);
    let ends = (from_top(start), from_top(end));
    assert_eq!(ends.0 < ends.1, sewn_from_top(top_first));

    // Its box, along its seam and across it.
    let chord = (start - end).normalize();
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for p in &bag.points {
        let q = DVec2::new(chord.perp_dot(*p - end), chord.dot(*p - end));
        low = low.min(q);
        high = high.max(q);
    }
    let size = high - low;
    assert!(size.x <= BOX_MAX_MM[0] && size.y <= BOX_MAX_MM[1], "{size}");
    assert!((size.x - POCKET_WIDTH_MM).abs() < 1e-6, "{size}");
    assert!((size.y - POCKET_DEPTH_MM).abs() < 1e-6, "{size}");
    for p in &bag.points {
        assert!(p.cmpge(bag.bbox[0]).all() && p.cmple(bag.bbox[1]).all());
    }

    // A hand goes in, and the grain is that of the piece: upright.
    assert!(bag.label_room_mm >= POCKET_ROOM_MIN_MM);
    let mut inside = false;
    for w in bag.points.windows(2) {
        let d = w[1] - w[0];
        let part = ((bag.label_at - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        assert!((w[0] + d * part).distance(bag.label_at) >= bag.label_room_mm - 1e-9);
        if (w[0].y > bag.label_at.y) != (w[1].y > bag.label_at.y) {
            let x = w[0].x + d.x * (bag.label_at.y - w[0].y) / d.y;
            inside ^= x > bag.label_at.x;
        }
    }
    assert!(inside, "the name is outside the bag");
    let [lower, upper] = bag.grain;
    assert!(lower.x.to_bits() == upper.x.to_bits() && lower.y > upper.y);
    assert!(lower.distance(bag.label_at) < bag.label_room_mm);
    assert!(upper.distance(bag.label_at) < bag.label_room_mm);
}

fn seam(bend: f64, top_first: bool, tilt: f64) -> Seam {
    Seam {
        len: 330.0,
        bend,
        step: 9.0,
        top_first,
        tilt,
    }
}

#[test]
fn a_bag_on_a_straight_seam_and_on_the_tightest_arcs() {
    for bend in [0.0, 1.0 / 150.0, -1.0 / 150.0, 1.0 / 400.0, -1.0 / 400.0] {
        for top_first in [true, false] {
            for tilt in [0.0, 0.3, -0.5] {
                for span in [[70.0, 260.0], [70.0, 310.0], [0.0, 160.0]] {
                    let piece = seam(bend, top_first, tilt).piece();
                    assert!(piece.signed_area() < 0.0);
                    let bag = cut(&piece, span, top_first).unwrap_or_else(|why| {
                        panic!("{why:?} at bend {bend}, top first {top_first}, {span:?}")
                    });
                    check(&piece, span, top_first, &bag);
                }
            }
        }
    }
}

#[test]
fn the_stretch_may_end_where_the_edge_does_and_not_beyond() {
    let piece = seam(0.001, true, 0.1).piece();
    let len = piece.edges[0].len_mm;
    let bag = cut(&piece, [len - 190.0, len], true).expect("a bag to the end");
    check(&piece, [len - 190.0, len], true, &bag);
    assert_eq!(
        cut(&piece, [len - 189.0, len + 1.0], true),
        Err(PocketError::Short)
    );
    assert_eq!(
        cut(&piece, [len + 5.0, len + 195.0], false),
        Err(PocketError::Short)
    );
    assert_eq!(cut(&piece, [70.0, 260.0], true).err(), None);
    assert_eq!(PatternPiece::new().edges.len(), 0);
    assert_eq!(
        cut(&PatternPiece::new(), [70.0, 260.0], true),
        Err(PocketError::Shape)
    );
    let mut out = piece.clone();
    let input = PocketInput {
        outline: &piece,
        edge: 0,
        span_mm: [len, len + 190.0],
        top_first: true,
    };
    assert!(pocket_bag(&input, &mut PocketWorkspace::new(), &mut out).is_err());
    assert!(out.is_empty(), "a refusal leaves nothing behind");
}

#[test]
fn no_bag_where_it_would_be_wrong() {
    // A seam tighter than a bag follows on both its pieces.
    for bend in [1.0 / 90.0, -1.0 / 90.0] {
        let piece = Seam {
            len: 260.0,
            ..seam(bend, true, 0.0)
        }
        .piece();
        assert_eq!(cut(&piece, [30.0, 220.0], true), Err(PocketError::Shape));
    }
    let piece = seam(0.0, false, 0.0).piece();
    // A stretch as long as the bag is deep, or longer; no stretch at all;
    // numbers that are none.
    for span in [
        [10.0, 256.0],
        [10.0, 300.0],
        [100.0, 100.0],
        [200.0, 100.0],
        [-5.0, 185.0],
        [f64::NAN, 190.0],
        [0.0, f64::INFINITY],
    ] {
        assert_eq!(
            cut(&piece, span, false),
            Err(PocketError::Shape),
            "{span:?}"
        );
    }
    // An edge that is not there.
    let mut out = PatternPiece::new();
    let input = PocketInput {
        outline: &piece,
        edge: 9,
        span_mm: [70.0, 260.0],
        top_first: false,
    };
    let done = pocket_bag(&input, &mut PocketWorkspace::new(), &mut out);
    assert_eq!(done, Err(PocketError::Shape));
    // A seam that turns a corner where the bag would be sewn.
    let mut bent = seam(0.0, true, 0.0).piece();
    for p in &mut bent.points[20..=36] {
        p.x += (p.y - 180.0).max(0.0) * 0.9;
    }
    assert_eq!(cut(&bent, [70.0, 260.0], true), Err(PocketError::Shape));
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let piece = seam(-0.004, false, 0.4).piece();
    let other = seam(0.006, true, -0.2).piece();
    let fresh = cut(&piece, [70.0, 260.0], false).expect("a bag");
    let (mut ws, mut out) = (PocketWorkspace::new(), PatternPiece::new());
    let dirty = PocketInput {
        outline: &other,
        edge: 0,
        span_mm: [20.0, 250.0],
        top_first: true,
    };
    pocket_bag(&dirty, &mut ws, &mut out).expect("another bag");
    let input = PocketInput {
        outline: &piece,
        edge: 0,
        span_mm: [70.0, 260.0],
        top_first: false,
    };
    pocket_bag(&input, &mut ws, &mut out).expect("a bag");
    assert_eq!(out, fresh);
    for (a, b) in out.points.iter().zip(&fresh.points) {
        assert_eq!(a.x.to_bits(), b.x.to_bits());
        assert_eq!(a.y.to_bits(), b.y.to_bits());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// On every stretch the plan allows (160 to 240 mm, radius from 150 mm,
    /// either way) there is a bag, and it is right.
    #[test]
    fn a_gentle_seam_always_takes_a_bag_that_is_right(
        tightness in -1.0_f64..=1.0,
        step in 4.0_f64..25.0,
        top_first in any::<bool>(),
        tilt in -0.7_f64..0.7,
        from in 0.0_f64..80.0,
        asked in 160.0_f64..=240.0,
        beyond in 0.5_f64..60.0,
    ) {
        let seam = Seam {
            len: from + asked + beyond,
            bend: tightness / 150.0,
            step,
            top_first,
            tilt,
        };
        let piece = seam.piece();
        let span = [from, from + asked];
        let bag = cut(&piece, span, top_first);
        prop_assert!(bag.is_ok(), "{:?}", bag.err());
        check(&piece, span, top_first, &bag.expect("a bag"));
    }
}
