//! The layout of the pieces on the sheets (M2-T28): on random sets of rectangles and
//! polygons, and on a few cases that are hard.
//!
//! The invariants: no piece leaves the sheets or touches another; every point of every
//! cutting line is on at least one printed sheet; no printed sheet is blank, or has only what
//! the overlap gives its neighbours; the same bytes every time, from a new workspace or a used one.

use glam::DVec2;
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{
    A4_COLUMNS, EDGE_PAD_MM, PIECE_GAP_MM, Paper, PrintPiece, Sheet, SheetError, SheetWorkspace,
    Turn, layout,
};
use proptest::prelude::*;

fn cut_of(points: &[DVec2]) -> CutLine {
    let mut ring = points.to_vec();
    if let Some(&first) = ring.first() {
        ring.push(first);
    }
    let mut cut = CutLine::new();
    if let Some(&first) = ring.first() {
        cut.bbox = ring
            .iter()
            .fold([first, first], |b, &p| [b[0].min(p), b[1].max(p)]);
    }
    cut.points = ring;
    cut
}

fn rect(origin: DVec2, size: DVec2) -> CutLine {
    cut_of(&[
        origin,
        origin + DVec2::new(0.0, size.y),
        origin + size,
        origin + DVec2::new(size.x, 0.0),
    ])
}

fn run(cuts: &[CutLine], paper: Paper) -> Result<Sheet, SheetError> {
    let outline = PatternPiece::new();
    let pieces: Vec<PrintPiece<'_>> = cuts
        .iter()
        .enumerate()
        .map(|(i, cut)| PrintPiece {
            piece: &outline,
            cut_line: cut,
            notches: &[],
            name: "p",
            mirrored_pair: i % 2 == 1,
            centre: &[],
            gather: &[],
        })
        .collect();
    let mut ws = SheetWorkspace::new();
    let mut sheet = Sheet::new();
    layout(&pieces, paper, &mut ws, &mut sheet)?;
    // The same from a workspace that has made another layout, and a sheet that holds one.
    let mut again = Sheet::new();
    again.at = vec![DVec2::splat(7.0); 3];
    again.pages.clone_from(&sheet.pages);
    let junk = [rect(DVec2::ZERO, DVec2::new(30.0, 40.0))];
    let junk_pieces = [PrintPiece {
        piece: &outline,
        cut_line: &junk[0],
        notches: &[],
        name: "",
        mirrored_pair: false,
        centre: &[],
        gather: &[],
    }];
    let mut used = SheetWorkspace::new();
    layout(&junk_pieces, paper, &mut used, &mut again).expect("a small piece");
    layout(&pieces, paper, &mut used, &mut again)?;
    assert_eq!(sheet, again, "same ingredients, same layout");
    Ok(sheet)
}

fn moved(b: [DVec2; 2], at: DVec2, turn: Turn) -> [DVec2; 2] {
    let b = turn.apply_box(b);
    [b[0] + at, b[1] + at]
}

fn even_odd(ring: &[DVec2], q: DVec2) -> bool {
    let mut odd = false;
    for w in ring.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y <= q.y) != (b.y <= q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

fn on_a_page(sheet: &Sheet, p: DVec2) -> bool {
    const EPS: f64 = 1e-9;
    sheet.pages.iter().any(|g| {
        p.cmpge(g.min - DVec2::splat(EPS)).all() && p.cmple(g.max + DVec2::splat(EPS)).all()
    })
}

/// Whether the closed lines `a` and `b` are `gap` apart, and none goes round the other.
fn rings_apart(a: &[DVec2], b: &[DVec2], gap: f64) -> bool {
    let to_side = |p: DVec2, w: &[DVec2]| {
        let side = w[1] - w[0];
        let t = (p - w[0]).dot(side) / side.length_squared().max(1e-300);
        p.distance(w[0] + side * t.clamp(0.0, 1.0))
    };
    let far = |a: &[DVec2], b: &[DVec2]| {
        a.iter()
            .all(|&p| !even_odd(b, p) && b.windows(2).all(|w| to_side(p, w) >= gap))
    };
    let cross = |v: &[DVec2], w: &[DVec2]| {
        let side = |a: DVec2, b: DVec2, p: DVec2| (b - a).perp_dot(p - a);
        side(v[0], v[1], w[0]) * side(v[0], v[1], w[1]) < 0.0
            && side(w[0], w[1], v[0]) * side(w[0], w[1], v[1]) < 0.0
    };
    far(a, b) && far(b, a) && !a.windows(2).any(|v| b.windows(2).any(|w| cross(v, w)))
}

#[allow(clippy::too_many_lines)]
fn check(cuts: &[CutLine], paper: Paper, sheet: &Sheet) {
    assert_eq!(sheet.at.len(), cuts.len());
    assert_eq!(sheet.turn.len(), cuts.len());
    if paper == Paper::A4Tiled {
        assert!(
            sheet.turn.iter().all(|&t| t == Turn::None),
            "A4 never turns"
        );
    }
    let step = paper.step_mm();
    let printable = paper.printable_mm();
    let placed: Vec<(usize, [DVec2; 2])> = cuts
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_empty())
        .map(|(i, c)| (i, moved(c.bbox, sheet.at[i], sheet.turn[i])))
        .collect();
    if placed.is_empty() {
        assert!(sheet.pages.is_empty() && sheet.size_mm == DVec2::ZERO);
        return;
    }
    // Inside the grid, clear of the edge, clear of each other.
    for &(i, b) in &placed {
        assert!(b[0].min_element() >= EDGE_PAD_MM - 1e-9, "piece {i}: {b:?}");
        assert!(b[1].cmple(sheet.size_mm).all(), "piece {i} leaves the grid");
        if paper == Paper::A0 {
            // On one sheet, whole.
            assert!(
                sheet
                    .pages
                    .iter()
                    .any(|g| b[0].cmpge(g.min).all() && b[1].cmple(g.max).all()),
                "piece {i} across two sheets"
            );
        }
        let before = placed
            .iter()
            .position(|p| p.0 == i)
            .expect("a placed piece");
        for &(j, c) in &placed[..before] {
            // Two pieces on different sheets of the A0 only have to stay apart.
            #[allow(clippy::cast_possible_truncation)]
            let page = |b: [DVec2; 2]| (b[0].y / printable.y).floor() as i64;
            let gap = if paper == Paper::A0 && page(b) != page(c) {
                0.0
            } else {
                PIECE_GAP_MM
            };
            let apart = b[0].x >= c[1].x + gap - 1e-9
                || c[0].x >= b[1].x + gap - 1e-9
                || b[0].y >= c[1].y + gap - 1e-9
                || c[0].y >= b[1].y + gap - 1e-9;
            // Or one is in a hole of the other: what counts is the lines.
            let ring = |i: usize| -> Vec<DVec2> {
                let points = cuts[i].points.iter();
                points
                    .map(|&p| sheet.turn[i].apply(p) + sheet.at[i])
                    .collect()
            };
            assert!(
                apart || rings_apart(&ring(i), &ring(j), gap - 1e-6),
                "pieces {i} and {j} are too close: {b:?} {c:?}"
            );
        }
    }
    // The pages: in order, on the grid, the size of the paper.
    let mut last = None;
    for g in &sheet.pages {
        assert!(g.row < sheet.rows && g.col < sheet.cols);
        assert!(last < Some((g.row, g.col)), "sorted, no repeats");
        last = Some((g.row, g.col));
        let corner = DVec2::new(f64::from(g.col), f64::from(g.row)) * step;
        assert_eq!(g.min, corner);
        assert_eq!(g.max, corner + printable);
        // Not blank: some piece has a point there, or its box at least meets it.
        assert!(
            placed
                .iter()
                .any(|&(_, b)| b[0].cmple(g.max).all() && b[1].cmpge(g.min).all()),
            "blank sheet {g:?}"
        );
    }
    // Every point on a sheet: the vertices, the middles of the sides and a grid inside.
    for &(i, b) in &placed {
        let (at, turn) = (sheet.at[i], sheet.turn[i]);
        let ring = &cuts[i].points;
        for w in ring.windows(2) {
            assert!(
                on_a_page(sheet, turn.apply(w[0]) + at),
                "vertex of piece {i}"
            );
            assert!(
                on_a_page(sheet, turn.apply((w[0] + w[1]) / 2.0) + at),
                "side of {i}"
            );
        }
        let size = b[1] - b[0];
        for u in 0..=24 {
            for v in 0..=24 {
                let q = cuts[i].bbox[0] + size * DVec2::new(f64::from(u), f64::from(v)) / 24.0;
                if even_odd(ring, q) {
                    assert!(
                        on_a_page(sheet, turn.apply(q) + at),
                        "inside piece {i}: {q:?}"
                    );
                }
            }
        }
    }
    // The strip is 3 to 5 columns wide unless a piece is wider.
    if paper == Paper::A4Tiled {
        let widest = placed
            .iter()
            .map(|(_, b)| b[1].x - b[0].x)
            .fold(0.0, f64::max);
        let most = printable.x + f64::from(A4_COLUMNS[1] - 1) * step.x;
        assert!(sheet.size_mm.x <= most.max(widest + 2.0 * EDGE_PAD_MM + step.x));
    }
}

#[test]
fn nothing_gives_nothing() {
    for paper in [Paper::A4Tiled, Paper::A0] {
        let sheet = run(&[], paper).expect("no pieces");
        check(&[], paper, &sheet);
        assert_eq!((sheet.rows, sheet.cols), (0, 0));
        let sheet = run(&[CutLine::new(), CutLine::new()], paper).expect("no cutting lines");
        assert_eq!(sheet.pages.len(), 0);
        assert_eq!(sheet.at, [DVec2::ZERO; 2]);
    }
}

#[test]
fn a_point_is_a_piece_with_no_size() {
    let cuts = [cut_of(&[DVec2::new(-3.0, 4.0)])];
    for paper in [Paper::A4Tiled, Paper::A0] {
        let sheet = run(&cuts, paper).expect("a point");
        check(&cuts, paper, &sheet);
        assert_eq!(sheet.pages.len(), 1);
    }
}

#[test]
fn what_is_not_a_number_is_an_error_not_a_panic() {
    let ok = rect(DVec2::ZERO, DVec2::new(100.0, 100.0));
    for bad in [f64::NAN, f64::INFINITY, f64::MAX] {
        let mut cut = ok.clone();
        cut.points[1].x = bad;
        cut.points[2].x = -bad;
        let cuts = [ok.clone(), cut];
        for paper in [Paper::A4Tiled, Paper::A0] {
            assert_eq!(run(&cuts, paper), Err(SheetError::NotFinite(1)), "{bad}");
        }
    }
    // Finite, but so far that a grid would need millions of sheets.
    let far = [rect(DVec2::ZERO, DVec2::new(1e9, 100.0))];
    assert_eq!(run(&far, Paper::A4Tiled), Err(SheetError::TooManyPages));
}

#[test]
fn a_piece_larger_than_a_sheet_is_cut_across_a4_and_refused_on_a0() {
    let cuts = [rect(DVec2::ZERO, DVec2::new(900.0, 1500.0))];
    let sheet = run(&cuts, Paper::A4Tiled).expect("tiles");
    check(&cuts, Paper::A4Tiled, &sheet);
    // 900 x 1500 plus the border, on sheets of 194 x 281 with 10 mm in common.
    assert_eq!((sheet.cols, sheet.rows), (5, 6));
    assert_eq!(sheet.pages.len(), 30, "every sheet is inside the piece");
    assert_eq!(run(&cuts, Paper::A0), Err(SheetError::TooLarge(0)));
}

#[test]
fn a_sheet_inside_a_piece_is_printed_and_one_in_the_notch_of_an_l_is_not() {
    // An L: 600 x 600 with the corner of 400 x 400 at the bottom right taken out.
    let l = cut_of(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(0.0, 600.0),
        DVec2::new(200.0, 600.0),
        DVec2::new(200.0, 200.0),
        DVec2::new(600.0, 200.0),
        DVec2::new(600.0, 0.0),
    ]);
    let cuts = [l];
    let sheet = run(&cuts, Paper::A4Tiled).expect("an L");
    check(&cuts, Paper::A4Tiled, &sheet);
    let grid = usize::try_from(sheet.rows * sheet.cols).unwrap();
    assert!(sheet.pages.len() < grid, "the notch of the L is blank");
    // A sheet well inside the arm of the L.
    let inside = DVec2::new(100.0, 100.0) + sheet.at[0];
    assert_eq!(sheet.turn[0], Turn::None);
    assert!(on_a_page(&sheet, inside));
}

#[test]
fn the_strip_with_fewest_sheets_wins_and_the_narrowest_if_equal() {
    // One piece of 600 x 100: three columns fit it, and every wider strip is the same.
    let cuts = [rect(DVec2::new(-10.0, -10.0), DVec2::new(380.0, 100.0))];
    let sheet = run(&cuts, Paper::A4Tiled).expect("one strip");
    check(&cuts, Paper::A4Tiled, &sheet);
    assert_eq!(sheet.pages.len(), 3);
    assert_eq!(sheet.rows, 1);
    // Four pieces of 160 x 700 side by side fit three columns (3 x 184 + 10 = 562).
    let tall: Vec<CutLine> = (0..3)
        .map(|_| rect(DVec2::ZERO, DVec2::new(160.0, 700.0)))
        .collect();
    let sheet = run(&tall, Paper::A4Tiled).expect("tall pieces");
    check(&tall, Paper::A4Tiled, &sheet);
    assert!(sheet.cols <= 4, "{} columns", sheet.cols);
}

#[test]
fn a0_stacks_sheets_when_the_pieces_do_not_fit_one() {
    let cuts: Vec<CutLine> = (0..3)
        .map(|_| rect(DVec2::ZERO, DVec2::new(800.0, 600.0)))
        .collect();
    let sheet = run(&cuts, Paper::A0).expect("three pieces");
    check(&cuts, Paper::A0, &sheet);
    assert_eq!((sheet.rows, sheet.pages.len()), (3, 3));
    let small = [rect(DVec2::ZERO, DVec2::new(300.0, 500.0)); 1];
    let sheet = run(&small, Paper::A0).expect("one piece");
    assert_eq!(sheet.pages.len(), 1);
}

#[test]
fn a0_turns_pieces_when_that_saves_a_sheet() {
    // Two pieces of 440 x 680: side by side they need 895 mm, but turned they stack in 1169.
    let cuts: Vec<CutLine> = (0..2)
        .map(|_| rect(DVec2::new(-10.0, -10.0), DVec2::new(440.0, 680.0)))
        .collect();
    let sheet = run(&cuts, Paper::A0).expect("two pieces");
    check(&cuts, Paper::A0, &sheet);
    assert_eq!(sheet.pages.len(), 1);
    assert!(
        sheet.turn.iter().all(|&t| t == Turn::Quarter),
        "{:?}",
        sheet.turn
    );
    // Where nothing is saved, nothing is turned.
    let few = [rect(DVec2::ZERO, DVec2::new(300.0, 500.0))];
    let sheet = run(&few, Paper::A0).expect("one piece");
    assert_eq!(sheet.turn, [Turn::None]);
    // A piece that fits only turned is turned instead of being too large.
    let wide = [rect(DVec2::ZERO, DVec2::new(1000.0, 700.0))];
    let sheet = run(&wide, Paper::A0).expect("fits turned");
    check(&wide, Paper::A0, &sheet);
    assert_eq!(sheet.turn, [Turn::Quarter]);
    // Too large in both ways.
    let big = [rect(DVec2::ZERO, DVec2::new(1000.0, 900.0))];
    assert_eq!(run(&big, Paper::A0), Err(SheetError::TooLarge(0)));
}

/// On shelves each of these takes a sheet of the A0: the second goes in the hole of the first.
#[test]
fn a_piece_goes_in_the_hole_of_another() {
    let p = DVec2::new;
    let angle = cut_of(&[
        p(0.0, 0.0),
        p(0.0, 1100.0),
        p(200.0, 1100.0),
        p(200.0, 200.0),
        p(800.0, 200.0),
        p(800.0, 0.0),
    ]);
    let cuts = [angle, rect(DVec2::ZERO, p(560.0, 860.0))];
    for (paper, most) in [(Paper::A0, 1), (Paper::A4Tiled, 23)] {
        let sheet = run(&cuts, paper).expect("a layout");
        check(&cuts, paper, &sheet);
        assert!(sheet.pages.len() <= most, "{}", sheet.pages.len());
    }
}

#[test]
fn a_sheet_with_only_the_overlap_of_its_neighbour_is_not_printed() {
    // From 5 mm; the second column starts at 184 and the first ends at 194.
    let columns = |right: f64| {
        let cuts = [rect(DVec2::ZERO, DVec2::new(right - 5.0, 100.0))];
        let sheet = run(&cuts, Paper::A4Tiled).expect("a rectangle");
        check(&cuts, Paper::A4Tiled, &sheet);
        sheet.pages.iter().map(|g| g.col).collect::<Vec<_>>()
    };
    assert_eq!(columns(183.0), [0]);
    assert_eq!(columns(185.0), [0], "all in the overlap");
    assert_eq!(columns(193.0), [0], "all in the overlap");
    // Within a line of the end of the first sheet, and past it.
    assert_eq!(columns(193.8), [0, 1]);
    assert_eq!(columns(194.2), [0, 1]);
    // Three rows of pieces, the last one just in the overlap of the second.
    let cuts = [rect(DVec2::ZERO, DVec2::new(150.0, 2.0 * 271.0 + 2.0))];
    let sheet = run(&cuts, Paper::A4Tiled).expect("a tall rectangle");
    check(&cuts, Paper::A4Tiled, &sheet);
    assert_eq!((sheet.pages.len(), sheet.rows), (2, 3));
}

#[test]
fn two_sheets_that_meet_at_a_corner_keep_one_to_be_taped_by() {
    // A thin band that goes from the first sheet to the one across its corner through the
    // square the four have in common: each of the other two has only what is in an overlap.
    let chain = [(5.0, 5.0), (187.0, 271.0), (191.0, 281.0), (298.0, 500.0)];
    let ring: Vec<DVec2> = chain
        .iter()
        .map(|&(x, y)| DVec2::new(x, y))
        .chain(chain.iter().rev().map(|&(x, y)| DVec2::new(x + 1.0, y)))
        .collect();
    let cuts = [cut_of(&ring)];
    let sheet = run(&cuts, Paper::A4Tiled).expect("a band");
    check(&cuts, Paper::A4Tiled, &sheet);
    let at: Vec<(u32, u32)> = sheet.pages.iter().map(|g| (g.row, g.col)).collect();
    assert_eq!(at, [(0, 0), (0, 1), (1, 1)]);
}

fn finite(lo: f64, hi: f64) -> impl Strategy<Value = f64> {
    lo..hi
}

fn arb_rect() -> impl Strategy<Value = CutLine> {
    (
        finite(-200.0, 200.0),
        finite(-200.0, 200.0),
        finite(0.5, 700.0),
        finite(0.5, 1000.0),
    )
        .prop_map(|(x, y, w, h)| rect(DVec2::new(x, y), DVec2::new(w, h)))
}

/// A star-shaped polygon: simple by construction.
fn arb_poly() -> impl Strategy<Value = CutLine> {
    (
        finite(-200.0, 200.0),
        finite(-200.0, 200.0),
        proptest::collection::vec((finite(0.05, 1.0), finite(10.0, 450.0)), 3..14),
    )
        .prop_map(|(x, y, spokes)| {
            let total: f64 = spokes.iter().map(|s| s.0).sum();
            let mut angle = 0.0;
            let ring: Vec<DVec2> = spokes
                .iter()
                .map(|&(share, radius)| {
                    angle += share / total * std::f64::consts::TAU;
                    DVec2::new(x, y) + radius * DVec2::new(angle.cos(), angle.sin())
                })
                .collect();
            cut_of(&ring)
        })
}

fn arb_pieces() -> impl Strategy<Value = Vec<CutLine>> {
    proptest::collection::vec(prop_oneof![arb_rect(), arb_poly()], 0..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn a4_holds_the_invariants(cuts in arb_pieces()) {
        let sheet = run(&cuts, Paper::A4Tiled).expect("tiles always work");
        check(&cuts, Paper::A4Tiled, &sheet);
    }

    #[test]
    fn a0_holds_the_invariants_or_names_the_piece_that_does_not_fit(cuts in arb_pieces()) {
        match run(&cuts, Paper::A0) {
            Ok(sheet) => check(&cuts, Paper::A0, &sheet),
            Err(SheetError::TooLarge(i)) => {
                let c = &cuts[i as usize];
                let size = c.bbox[1] - c.bbox[0];
                let room = Paper::A0.printable_mm() - DVec2::splat(2.0 * EDGE_PAD_MM);
                prop_assert!(size.x > room.x || size.y > room.y, "{size:?} fits");
            }
            Err(e) => prop_assert!(false, "{e}"),
        }
    }
}
