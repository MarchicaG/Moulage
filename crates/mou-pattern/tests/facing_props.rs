//! The facing of a border (M8, `docs/plans/M8-paramontura.md`, T2) on
//! garments made by hand: the lengths, the ends, the darts and the width
//! are known in closed form; on borders drawn at random, what is given is
//! always a piece that can be sewn, or nothing.

#![allow(clippy::float_cmp)]

mod facing_common;

use facing_common::{Cut, Dart, Garment, Panel};
use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::band::BandCorner;
use mou_pattern::facing::{
    FACING_LENGTH_TOL_MM, FACING_MIN_MM, FACING_WIDTH_MM, FacingEnd, FacingError, FacingInput,
    FacingPiece, FacingSpec, FacingWorkspace, INNER_FAR, INNER_NEAR, NARROWER_MM, facing,
};
use mou_pattern::outline::{CentreKind, Contact, PatternPiece};
use mou_pattern::rings::Place;
use proptest::prelude::*;

/// How far a mouth may stay open, and a fold end be off its line, mm.
const CLOSED_TOL_MM: f64 = 1e-6;

fn cut_facing(cut: &Cut, ring: usize, spec: &FacingSpec<'_>) -> Result<FacingPiece, FacingError> {
    let mut out = FacingPiece::new();
    let pieces = cut.pieces();
    let input = FacingInput {
        table: &cut.table,
        pieces: &pieces,
        rings: &cut.rings,
        ring,
    };
    let done = facing(&input, spec, &mut FacingWorkspace::new(), &mut out);
    if done.is_err() {
        assert_eq!(out, FacingPiece::new(), "a refusal leaves nothing");
    }
    done.map(|()| out)
}

fn plain(width_mm: f64) -> FacingSpec<'static> {
    FacingSpec {
        width_mm,
        open: &[],
    }
}

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn distance(line: &[DVec2], p: DVec2) -> f64 {
    line.windows(2)
        .map(|w| {
            let span = w[1] - w[0];
            let t = ((p - w[0]).dot(span) / span.length_squared()).clamp(0.0, 1.0);
            (w[0] + span * t).distance(p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether two closed segments have a point in common, exactly.
fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    if o1 == 0.0 && o2 == 0.0 && o3 == 0.0 && o4 == 0.0 {
        let within =
            |p: DVec2, q: DVec2, x: DVec2| x.cmpge(p.min(q)).all() && x.cmple(p.max(q)).all();
        return within(a, b, c) || within(a, b, d) || within(c, d, a) || within(c, d, b);
    }
    o1 * o2 <= 0.0 && o3 * o4 <= 0.0
}

/// A simple polygon: no two segments of the closed line `points` have a
/// point in common but the end two neighbours share.
fn assert_simple(points: &[DVec2]) {
    let count = points.len() - 1;
    for first in 0..count {
        assert_ne!(points[first], points[first + 1], "no empty segment");
        for second in first + 2..count {
            if first == 0 && second == count - 1 {
                continue;
            }
            let hit = meet(
                points[first],
                points[first + 1],
                points[second],
                points[second + 1],
            );
            assert!(!hit, "segments {first} and {second} meet");
        }
    }
}

/// Whether `p` is inside the closed line `points`, by the crossings of the
/// half line to its right (Shimrat 1962), or on it within [`CLOSED_TOL_MM`].
fn within(points: &[DVec2], p: DVec2) -> bool {
    let crossings = points
        .windows(2)
        .filter(|w| {
            let (a, b) = (w[0], w[1]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count();
    crossings % 2 == 1 || distance(points, p) <= CLOSED_TOL_MM
}

/// Everything a facing that is given promises. Returns the outlines.
#[allow(clippy::too_many_lines)]
fn check(cut: &Cut, out: &FacingPiece) -> Vec<PatternPiece> {
    let w = out.width_mm;
    assert!((FACING_MIN_MM..=FACING_WIDTH_MM).contains(&w), "width {w}");
    assert!(!out.parts.is_empty(), "a part");
    let mut outlines = Vec::new();
    for (k, part) in out.parts.iter().enumerate() {
        let mut piece = PatternPiece::new();
        out.outline(k, &mut piece);
        assert_eq!(piece.edges.len(), 4, "four edges");
        assert_eq!(piece.contact, Contact::None);
        assert!(piece.signed_area() < 0.0, "the way a piece runs");
        assert_eq!(piece.points.first(), piece.points.last(), "closed");
        assert_eq!(piece.bbox[0], DVec2::ZERO);
        for p in &piece.points {
            assert!(p.cmpge(DVec2::ZERO).all() && p.cmple(piece.bbox[1]).all());
        }
        // The sewn edge is as long as the border.
        let garment = &cut.outlines[part.piece as usize];
        let edges = out.edges_of(k);
        let printed: f64 = edges.iter().map(|e| e.printed_mm).sum();
        let drawn: f64 = edges
            .iter()
            .map(|e| garment.edges[e.edge as usize].len_mm)
            .sum();
        let sewn = piece.edge_points(0);
        assert!((length(sewn) - printed).abs() <= FACING_LENGTH_TOL_MM);
        assert!((length(sewn) - drawn).abs() <= FACING_LENGTH_TOL_MM);
        assert!((part.sewn_mm - piece.edges[0].len_mm).abs() <= 1e-9);
        for (edge, e) in piece.edges.iter().enumerate() {
            assert!((length(piece.edge_points(edge)) - e.len_mm).abs() <= 1e-9);
        }
        // The ends are as long as the facing is wide.
        for (end, edge) in [(0, 3), (1, 1)] {
            let len = piece.edges[edge].len_mm;
            assert!((len - w).abs() <= FACING_LENGTH_TOL_MM, "end {len}");
            if part.ends[end] == FacingEnd::Fold {
                // The edge of the piece the end runs along.
                let sides = garment.edges.len();
                let fold = if end == 0 {
                    (edges[0].edge as usize + sides - 1) % sides
                } else {
                    (edges[edges.len() - 1].edge as usize + 1) % sides
                };
                let centre = cut.centres[part.piece as usize][fold];
                assert_eq!(centre, Some(CentreKind::Fold));
                let line = garment.edge_points(fold);
                let (a, b) = (line[0], line[line.len() - 1]);
                let dir = (b - a).normalize();
                for p in piece.edge_points(edge) {
                    let off = (*p + out.origin(k) - a).perp_dot(dir);
                    assert!(off.abs() <= CLOSED_TOL_MM, "off the fold by {off}");
                }
            }
        }
        // The inner edge keeps its distance.
        for p in piece.edge_points(2) {
            let d = distance(sewn, *p);
            assert!(
                (INNER_NEAR * w..=INNER_FAR * w).contains(&d),
                "inner edge at {d} of {w}"
            );
        }
        assert_simple(&piece.points);
        // A mouth is a point of the sewn edge, and what is beyond it has
        // only been moved: it is as far from end to end as on the garment.
        let darts = out.darts_of(k);
        assert_eq!(darts.len() + 1, edges.len(), "a dart between two edges");
        let mut at = 0.0;
        let mut marks = vec![0.0];
        for pair in sewn.windows(2) {
            at += pair[0].distance(pair[1]);
            marks.push(at);
        }
        let mut from = 0.0;
        for (i, e) in edges.iter().enumerate() {
            let to = from + e.printed_mm;
            let find = |mm: f64| {
                let i = marks
                    .iter()
                    .position(|m| (m - mm).abs() <= CLOSED_TOL_MM)
                    .expect("a point of the sewn edge at the mouth");
                sewn[i]
            };
            if i > 0 {
                assert!((darts[i - 1] - from).abs() <= CLOSED_TOL_MM);
            }
            let line = garment.edge_points(e.edge as usize);
            let span = line[0].distance(line[line.len() - 1]);
            assert!((find(from).distance(find(to)) - span).abs() <= CLOSED_TOL_MM);
            from = to;
        }
        // Without a dart nothing is turned: the part is a strip of its
        // piece, where it is on the piece.
        if darts.is_empty() {
            for p in &piece.points {
                let at = *p + out.origin(k);
                assert!(within(&garment.points, at), "{at} is off the piece");
            }
        }
        assert!(within(&piece.points, piece.label_at), "the name inside");
        assert!(piece.label_room_mm > 0.0);
        assert!(piece.grain[0].y > piece.grain[1].y, "the grain upright");
        outlines.push(piece);
    }
    outlines
}

fn two_panels(front: CentreKind, back: CentreKind, tall: f64, bump: f64) -> Garment {
    Garment {
        panels: vec![
            Panel::plain(120.0, tall, bump),
            Panel::plain(110.0, tall, bump),
        ],
        front,
        back,
        copies: true,
    }
}

#[test]
fn a_scooped_border_on_the_fold_and_a_centre_seam() {
    let cut = two_panels(CentreKind::Fold, CentreKind::Seam, 300.0, -25.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    assert_eq!(out.width_mm, FACING_WIDTH_MM);
    assert_eq!(out.parts.len(), 2, "one part for each piece");
    let front = out.parts.iter().find(|p| p.piece == 0).expect("the front");
    let back = out.parts.iter().find(|p| p.piece == 1).expect("the back");
    // The top runs from the side seam to the centre front.
    assert!(matches!(front.ends[0], FacingEnd::Sewn { .. }));
    assert_eq!(front.ends[1], FacingEnd::Fold);
    assert!(!front.copy, "cut once on the fold");
    assert!(matches!(back.ends[0], FacingEnd::Sewn { .. }));
    assert!(matches!(back.ends[1], FacingEnd::Sewn { .. }));
    assert!(back.copy, "cut twice");
    // The two parts are sewn to each other along the same seam.
    assert_eq!(front.ends[0], back.ends[1]);
}

#[test]
fn a_bulging_border_gets_a_facing_too() {
    let cut = two_panels(CentreKind::Fold, CentreKind::Fold, 300.0, 30.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    assert!(out.parts.iter().all(|p| !p.copy));
}

#[test]
fn the_darts_are_closed_and_the_fold_stays() {
    let mut garment = two_panels(CentreKind::Fold, CentreKind::Fold, 300.0, -10.0);
    garment.panels[0].darts = vec![
        Dart {
            at: 0.4,
            mouth: 24.0,
            depth: 90.0,
        },
        Dart {
            at: -0.3,
            mouth: 16.0,
            depth: 70.0,
        },
    ];
    garment.panels[1].darts = vec![Dart {
        at: 0.0,
        mouth: 20.0,
        depth: 40.0,
    }];
    let cut = garment.cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    let outlines = check(&cut, &out);
    assert_eq!(out.parts.len(), 2);
    let k = out
        .parts
        .iter()
        .position(|p| p.piece == 0)
        .expect("the front");
    assert_eq!(out.darts_of(k).len(), 2);
    // The stretch on the fold is where it is on the piece, to the bit of a
    // sum: the last point of the sewn edge is the end of the fold.
    let fold = cut.outlines[0].edge_points(cut.outlines[0].edges.len() - 1)[0];
    let sewn = outlines[k].edge_points(0);
    let end = sewn[sewn.len() - 1] + out.origin(k);
    assert!(end.distance(fold) <= CLOSED_TOL_MM);
    // The darts take their mouths off the length of the top of the garment.
    let top: f64 = cut.tops[0]
        .iter()
        .map(|e| cut.outlines[0].edges[*e as usize].len_mm)
        .sum();
    assert!((out.parts[k].sewn_mm - top).abs() <= FACING_LENGTH_TOL_MM);
}

#[test]
fn a_shoulder_between_two_borders_gives_half_of_itself() {
    // The sides are 100 mm long and end on the bottom, which is free.
    let cut = two_panels(CentreKind::Fold, CentreKind::Seam, 100.0, -8.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    assert!((out.width_mm - 50.0).abs() <= 1e-9, "{}", out.width_mm);
    let cut = two_panels(CentreKind::Fold, CentreKind::Seam, 40.0, -2.0).cut();
    let none = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM));
    assert_eq!(none, Err(FacingError::Narrow));
}

#[test]
fn what_gets_none_says_why() {
    let garment = two_panels(CentreKind::Fold, CentreKind::Seam, 300.0, -25.0);
    let cut = garment.cut();
    let ring = cut.top_ring();
    assert_eq!(
        cut_facing(&cut, 999, &plain(FACING_WIDTH_MM)),
        Err(FacingError::NotClosed)
    );
    assert_eq!(
        cut_facing(&cut, ring, &plain(20.0)),
        Err(FacingError::Narrow)
    );
    assert_eq!(
        cut_facing(&cut, ring, &plain(f64::NAN)),
        Err(FacingError::Narrow)
    );
    let mut gathered = garment.clone();
    gathered.panels[1].gather = 1.5;
    let cut = gathered.cut();
    assert_eq!(
        cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)),
        Err(FacingError::Gathered)
    );
    // The centre back is sewn to a copy that is not there: an open chain.
    let mut open = garment;
    open.copies = false;
    let cut = open.cut();
    assert_eq!(
        cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)),
        Err(FacingError::NotClosed)
    );
}

#[test]
fn an_opening_turns_the_ends_back() {
    let cut = two_panels(CentreKind::Fold, CentreKind::Seam, 300.0, -25.0).cut();
    // The top of the side seam, on the traced side: the last edge of the
    // back panel starts there.
    let zip = [BandCorner {
        piece: 1,
        corner: u32::try_from(cut.outlines[1].edges.len() - 1).expect("small"),
        place: Place::default(),
    }];
    let spec = FacingSpec {
        width_mm: FACING_WIDTH_MM,
        open: &zip,
    };
    let out = cut_facing(&cut, cut.top_ring(), &spec).expect("a facing");
    check(&cut, &out);
    let front = out.parts.iter().find(|p| p.piece == 0).expect("the front");
    let back = out.parts.iter().find(|p| p.piece == 1).expect("the back");
    assert_eq!(front.ends, [FacingEnd::Turned, FacingEnd::Fold]);
    assert_eq!(back.ends[1], FacingEnd::Turned);
    assert!(matches!(back.ends[0], FacingEnd::Sewn { .. }));
    // A centre left open is one without being said.
    let cut = two_panels(CentreKind::Fold, CentreKind::Open, 300.0, -25.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    let back = out.parts.iter().find(|p| p.piece == 1).expect("the back");
    assert_eq!(back.ends[0], FacingEnd::Turned);
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let mut garment = two_panels(CentreKind::Fold, CentreKind::Seam, 300.0, -25.0);
    garment.panels[1].darts = vec![Dart {
        at: 0.2,
        mouth: 18.0,
        depth: 80.0,
    }];
    let cut = garment.cut();
    let other = two_panels(CentreKind::Seam, CentreKind::Fold, 200.0, 20.0).cut();
    let fresh = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    let (mut ws, mut out) = (FacingWorkspace::new(), FacingPiece::new());
    for garment in [&other, &cut] {
        let pieces = garment.pieces();
        let input = FacingInput {
            table: &garment.table,
            pieces: &pieces,
            rings: &garment.rings,
            ring: garment.top_ring(),
        };
        facing(&input, &plain(FACING_WIDTH_MM), &mut ws, &mut out).expect("a facing");
    }
    assert_eq!(out, fresh);
}

#[test]
fn a_dart_between_two_folds_has_no_facing() {
    let mut panel = Panel::plain(100.0, 300.0, -10.0);
    panel.darts = vec![Dart {
        at: 0.0,
        mouth: 12.0,
        depth: 60.0,
    }];
    let cut = Garment {
        panels: vec![panel],
        front: CentreKind::Fold,
        back: CentreKind::Fold,
        copies: true,
    }
    .cut();
    let none = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM));
    assert_eq!(none, Err(FacingError::Shape));
}

#[test]
fn a_piece_shallower_than_the_facing_has_none() {
    // Scooped down to 17 mm from the bottom, with sides of 60: a facing of
    // 30 would hang out of the piece in the middle.
    let cut = two_panels(CentreKind::Fold, CentreKind::Fold, 60.0, -43.0).cut();
    let none = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM));
    assert_eq!(none, Err(FacingError::Shape));
    // Deep enough everywhere, it has one.
    let cut = two_panels(CentreKind::Fold, CentreKind::Fold, 60.0, -15.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    assert!((out.width_mm - 30.0).abs() <= 1e-9);
}

#[test]
fn where_the_widest_does_not_fit_a_narrower_one_does() {
    // Sides of 120, so 60 at the ends; scooped down to 45 mm from the
    // bottom in the middle: 60 and 50 would hang out of the piece, 40 not.
    let cut = two_panels(CentreKind::Fold, CentreKind::Seam, 120.0, -75.0).cut();
    let out = cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)).expect("a facing");
    check(&cut, &out);
    assert_eq!(out.width_mm, 40.0);
    // Asked narrower than that, it is as asked.
    let out = cut_facing(&cut, cut.top_ring(), &plain(35.0)).expect("a facing");
    check(&cut, &out);
    assert_eq!(out.width_mm, 35.0);
}

/// How curved a border may be: the top of a panel is a parabola `bump`
/// high over a chord of `2 half`. Whatever is given is right; this says how
/// far it is given.
#[test]
fn how_curved_a_border_may_be() {
    let mut refused = Vec::new();
    for half in [80.0, 150.0, 220.0] {
        for step in -8..=8 {
            let ratio = 0.1 * f64::from(step);
            for darts in 0..=2 {
                let mut panel = Panel::plain(half, 300.0, ratio * half);
                panel.darts = (0..darts)
                    .map(|i| Dart {
                        at: if darts == 2 {
                            0.9 * f64::from(i) - 0.45
                        } else {
                            0.1
                        },
                        mouth: 20.0,
                        depth: 80.0,
                    })
                    .rev()
                    .collect();
                let cut = Garment {
                    panels: vec![panel.clone(), panel],
                    front: CentreKind::Fold,
                    back: CentreKind::Seam,
                    copies: true,
                }
                .cut();
                match cut_facing(&cut, cut.top_ring(), &plain(FACING_WIDTH_MM)) {
                    Ok(out) => {
                        check(&cut, &out);
                    }
                    Err(why) => {
                        assert_eq!(why, FacingError::Shape);
                        refused.push((half, ratio, darts));
                    }
                }
            }
        }
    }
    eprintln!("refused (half, bump over half, darts): {refused:?}");
    assert!(
        refused.iter().all(|(_, ratio, _)| ratio.abs() > 0.31),
        "{refused:?}"
    );
}

fn dart() -> impl Strategy<Value = (f64, f64, f64)> {
    (-0.5..0.5_f64, 8.0..30.0_f64, 30.0..120.0_f64)
}

fn panel() -> impl Strategy<Value = Panel> {
    (
        80.0..220.0_f64,
        -0.3..0.3_f64,
        prop::collection::vec(dart(), 0..=2),
    )
        .prop_map(|(half, bump, darts)| {
            // Two darts apart: one in each half of the top.
            let count = darts.len();
            let darts = darts
                .into_iter()
                .enumerate()
                .map(|(i, (at, mouth, depth))| Dart {
                    at: if count == 2 {
                        if i == 0 {
                            0.5 + 0.5 * at
                        } else {
                            -0.5 + 0.5 * at
                        }
                    } else {
                        at
                    },
                    mouth,
                    depth,
                })
                .collect();
            Panel {
                half,
                tall: 0.0,
                bump: bump * half,
                darts,
                gather: 1.0,
            }
        })
}

fn centre() -> impl Strategy<Value = CentreKind> {
    prop_oneof![
        Just(CentreKind::Fold),
        Just(CentreKind::Seam),
        Just(CentreKind::Open)
    ]
}

fn garment() -> impl Strategy<Value = Garment> {
    (
        prop::collection::vec(panel(), 1..=3),
        centre(),
        centre(),
        60.0..400.0_f64,
    )
        .prop_map(|(mut panels, front, back, tall)| {
            for panel in &mut panels {
                panel.tall = tall;
            }
            Garment {
                panels,
                front,
                back,
                copies: true,
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A piece that can be sewn, or none: never a wrong one. And a border
    /// that is gently curved always gets its facing.
    #[test]
    fn a_facing_is_right_or_is_not_there(garment in garment()) {
        let cut = garment.cut();
        let ring = cut.top_ring();
        prop_assume!(cut.rings.rings[ring].closed);
        let done = cut_facing(&cut, ring, &plain(FACING_WIDTH_MM));
        // A piece between two folds cannot close a dart and keep both.
        let folds = [garment.front, garment.back] == [CentreKind::Fold; 2];
        let held = garment.panels.len() == 1 && folds && !garment.panels[0].darts.is_empty();
        // A piece that is not much deeper than the facing is wide, or than
        // its darts are long, is not asked to hold one.
        let deep = garment.panels.iter().all(|p| {
            let least = p.tall + p.bump.min(0.0);
            // A dart as those of a garment: longer than the facing is wide,
            // and slender.
            let slender = |d: &Dart| d.depth >= 70.0 && d.mouth <= 0.3 * d.depth;
            least >= 1.5 * FACING_WIDTH_MM
                && p.darts.iter().all(|d| slender(d) && d.depth + 20.0 <= least)
        });
        let gentle = !held && deep && garment.panels.iter().all(|p| p.bump.abs() <= 0.15 * p.half);
        match done {
            Ok(out) => {
                check(&cut, &out);
                let pieces: Vec<u32> = out.parts.iter().map(|p| p.piece).collect();
                let all: Vec<u32> = (0..u32::try_from(garment.panels.len()).expect("few")).collect();
                let mut sorted = pieces.clone();
                sorted.sort_unstable();
                prop_assert_eq!(sorted, all, "one part for each piece");
                let room = 0.5 * garment.panels[0].tall;
                // The widest that fits, or one of the narrower ones.
                let widest = room.min(FACING_WIDTH_MM);
                let narrower = NARROWER_MM.contains(&out.width_mm) && out.width_mm < widest;
                prop_assert!((out.width_mm - widest).abs() <= 1e-6 || narrower);
                prop_assert!(!gentle || !narrower, "a gentle border made narrower");
            }
            Err(FacingError::Narrow) => prop_assert!(0.5 * garment.panels[0].tall < FACING_MIN_MM + 1e-6),
            Err(FacingError::Shape) => prop_assert!(!gentle, "a gentle border refused"),
            Err(other) => prop_assert!(false, "{other:?}"),
        }
    }
}
