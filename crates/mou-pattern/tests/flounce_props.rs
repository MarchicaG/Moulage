//! The rings of a flounce ([`mou_pattern::flounce`]): what the plan asks of them
//! (`docs/plans/M8-volant.md`, T1), on lines made at random and on those of
//! the reference garments.

use std::f64::consts::PI;

use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NOTCH_LEN_MM, Sewing, cut_line_with,
};
use mou_pattern::flounce::{
    FLOUNCE_CHORD_MM, FLOUNCE_CUT_MARGIN_MM, FLOUNCE_GAP_MM, FLOUNCE_INNER_MARGIN_MM,
    FLOUNCE_LEN_MAX_MM, FLOUNCE_NOTCH_CLEAR_MM, FLOUNCE_NOTCH_MM, FLOUNCE_RADIUS_MIN_MM,
    FLOUNCE_SNAP_MM, FLOUNCE_TAPER, FLOUNCE_TAPER_CLEAR_MM, FlounceError, FlounceInput,
    FlounceMark, FlounceOrigin, FlouncePiece, flounce,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{EDGE_PAD_MM, Paper};
use proptest::prelude::*;

/// What a length may miss the one asked, mm.
const LENGTH_TOL_MM: f64 = 0.01;

/// What the layout gives a piece on a sheet of A0.
fn a0() -> DVec2 {
    Paper::A0.printable_mm() - DVec2::splat(2.0 * EDGE_PAD_MM)
}

fn input(stretches_mm: &[f64]) -> FlounceInput<'_> {
    FlounceInput {
        stretches_mm,
        closed: true,
        tapered: [false; 2],
        depth_mm: 80.0,
        fullness: 2.0,
        sheet_mm: a0(),
    }
}

fn make(input: &FlounceInput<'_>) -> FlouncePiece {
    let mut out = FlouncePiece::new();
    flounce(input, &mut out).expect("a flounce");
    out
}

/// Whether two segments have a point in common, exactly.
#[allow(clippy::many_single_char_names)]
fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if a.max(b).cmplt(c.min(d)).any() || c.max(d).cmplt(a.min(b)).any() {
        return false;
    }
    let apart = |p, q, r, s| {
        let sides = [orient2d(p, q, r), orient2d(p, q, s)];
        sides.iter().all(|&x| x > 0.0) || sides.iter().all(|&x| x < 0.0)
    };
    !apart(a, b, c, d) && !apart(c, d, a, b)
}

/// Whether the closed polyline `line` is a simple polygon that runs
/// counter-clockwise as seen on the table, decided exactly.
fn simple(line: &[DVec2]) -> bool {
    let n = line.len() - 1;
    let area: f64 = line.windows(2).map(|w| w[0].perp_dot(w[1])).sum();
    let crossed = (0..n).any(|i| {
        (i + 2..n)
            .filter(|&j| i > 0 || j < n - 1)
            .any(|j| meet(line[i], line[i + 1], line[j], line[j + 1]))
    });
    line[0] == line[n] && area < 0.0 && !crossed
}

fn off(line: &[DVec2], p: DVec2) -> f64 {
    let to = |w: &[DVec2]| {
        let d = w[1] - w[0];
        let part = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        (w[0] + d * part).distance(p)
    };
    line.windows(2).map(to).fold(f64::INFINITY, f64::min)
}

/// The cutting line of ring `part`, by the function that prints it.
fn cut(piece: &FlouncePiece, part: usize, outline: &PatternPiece) -> CutLine {
    let edges = outline.edges.len();
    let widths: Vec<f64> = (0..edges).map(|e| piece.margin_mm(part, e)).collect();
    // The outer edge is free; so are the cuts with the margin of a hem.
    let inner = edges - 3;
    let free: Vec<bool> = (0..edges)
        .map(|e| e >= inner && widths[e] < FLOUNCE_CUT_MARGIN_MM)
        .collect();
    let mut out = CutLine::new();
    cut_line_with(
        outline,
        Allowances {
            widths: &widths,
            centre_x: f64::NAN,
            centre: &[],
        },
        Sewing {
            legs: &[],
            free: &free,
        },
        &mut AllowanceWorkspace::new(),
        &mut out,
    )
    .expect("a cutting line");
    out
}

/// Everything a flounce has to be.
fn check(input: &FlounceInput<'_>, piece: &FlouncePiece) {
    let total: f64 = input.stretches_mm.iter().sum();
    let (inner, outer) = (piece.radius_mm, piece.radius_mm + piece.depth_mm);
    assert!(inner >= FLOUNCE_RADIUS_MIN_MM);
    assert!((piece.fullness - outer / inner).abs() < 1e-12);
    assert!(piece.fullness <= input.fullness + 1e-12);

    let mut sewn = vec![0.0; input.stretches_mm.len()];
    let (mut long, mut from) = (0.0, 0.0);
    let (last, mut area) = (piece.parts().len() - 1, 0.0);
    let mean = total / f64::from(u32::try_from(piece.parts().len()).expect("a few"));
    let mut outline = PatternPiece::new();
    for (k, part) in piece.parts().iter().enumerate() {
        assert!((part.from_mm - from).abs() < 1e-6);
        assert!((part.len_mm - mean).abs() <= 2.0 * FLOUNCE_SNAP_MM + 1e-6);
        from += part.len_mm;

        piece.outline(k, &mut outline);
        let edges = outline.edges.len();
        assert_eq!(edges, part.stretches.len() + 3);
        for (edge, stretch) in outline.edges.iter().zip(part.stretches.clone()) {
            sewn[stretch as usize] += edge.len_mm;
        }
        long += outline.edges[edges - 2].len_mm;
        for (e, end, at) in [(edges - 3, 1, last), (edges - 1, 0, 0)] {
            let tapers = input.tapered[end] && !input.closed && k == at;
            assert_eq!(part.taper_mm[end] > 0.0, tapers);
            // A cut that is sewn to another is as long as that.
            let as_deep = (outline.edges[e].len_mm - piece.depth_mm).abs() < 1e-9;
            assert_eq!(as_deep, !tapers);
        }
        for (own, edge) in piece.far_mm(k).iter().zip(&outline.edges[edges - 3..]) {
            assert!((own - edge.len_mm).abs() < 1e-3 * own, "{own} {edge:?}");
        }
        area += outline.signed_area().abs();
        tapers(piece, k, &outline);

        assert_eq!(outline.bbox[0], DVec2::ZERO);
        let low = outline
            .points
            .iter()
            .fold(DVec2::INFINITY, |a, b| a.min(*b));
        assert_eq!(low, DVec2::ZERO);
        assert!(simple(&outline.points), "ring {k}");
        apart(piece, k);

        // The margins, by the function that prints them: they fit on the
        // sheet, and the gap of the ring is open all the way.
        let cut = cut(piece, k, &outline);
        assert!(simple(&cut.points), "margins of ring {k}");
        let (size, sheet) = (cut.size(), input.sheet_mm);
        assert!(
            size.cmple(sheet).all() || size.cmple(DVec2::new(sheet.y, sheet.x)).all(),
            "{size} on {sheet}"
        );

        // `at` is on the outline, and the notches are where they say.
        let line = &outline.points[..outline.edges[edges - 4].line.end as usize];
        for share in [0.0, 0.1, 0.37, 0.5, 0.92, 1.0] {
            let s = share * part.len_mm;
            assert!(off(line, piece.at(k, s, 0.0)) <= FLOUNCE_CHORD_MM);
            let out = piece.at(k, s, piece.depth_at(k, s));
            let far = outline.edges[edges - 3].line.start as usize;
            assert!(off(&outline.points[far..], out) <= FLOUNCE_CHORD_MM + 1e-9);
        }
        let grain = (outline.grain[1] - outline.grain[0]).normalize();
        assert!(grain.distance(piece.grain(k)) < 1e-9);
        assert!(off(&outline.points, outline.label_at) >= outline.label_room_mm - 1e-9);
        assert!(outline.label_room_mm > 12.0, "{}", outline.label_room_mm);
        notches(input, piece, k);
    }
    assert!((from - total).abs() < 1e-6);
    for (mm, asked) in sewn.iter().zip(input.stretches_mm) {
        assert!((mm - asked).abs() <= LENGTH_TOL_MM, "{mm} for {asked}");
    }
    if piece.tapered == [false; 2] {
        assert!((long - piece.fullness * total).abs() <= 1e-3 * piece.fullness * total);
    }
    assert!((area - piece.area_mm2()).abs() < 2e-3 * area, "{area}");
}

/// At an end that tapers the flounce comes out of the seam line, at 45° or more, and only gets deeper
/// from there, up to a joint or to the other taper.
fn tapers(piece: &FlouncePiece, part: usize, outline: &PatternPiece) {
    let own = &piece.parts()[part];
    let edges = outline.edges.len();
    let centre = piece.at(part, 0.0, -piece.radius_mm);
    let sum: f64 = own.taper_mm.iter().sum();
    assert!(sum <= (own.len_mm - FLOUNCE_TAPER_CLEAR_MM).max(0.5 * own.len_mm) + 1e-9);
    for (end, edge, inner) in [(0, edges - 1, 0), (1, edges - 3, edges - 4)] {
        let mm = own.taper_mm[end];
        if mm <= 0.0 {
            continue;
        }
        assert!(mm <= FLOUNCE_TAPER * piece.depth_mm);
        // From the point on, along both edges.
        let mut line = outline.edge_points(edge).to_vec();
        let mut seam = outline.edge_points(inner).to_vec();
        if end == 0 {
            line.reverse();
        } else {
            seam.reverse();
        }
        assert_eq!(line[0], seam[0]);
        let angle = (line[1] - line[0]).angle_to(seam[1] - seam[0]).abs();
        assert!(angle > 40.0_f64.to_radians(), "{}", angle.to_degrees());
        let far: Vec<f64> = line.iter().map(|p| p.distance(centre)).collect();
        assert!(far.windows(2).all(|w| w[1] > w[0]));
        assert!((far[0] - piece.radius_mm).abs() < 1e-9);
        assert!((far[far.len() - 1] - piece.radius_mm - piece.depth_mm).abs() < 1e-9);
        // It gets there with no corner; in a ring of a few mm, as the garment worn could have, the
        // chords are few.
        let next = if end == 0 {
            let outer = outline.edge_points(edges - 2);
            outer[outer.len() - 2]
        } else {
            outline.edge_points(edges - 2)[1]
        };
        let n = line.len();
        let corner = (line[n - 1] - line[n - 2]).angle_to(next - line[n - 1]);
        assert!(
            mm < 50.0 || corner.abs() < 8.0_f64.to_radians(),
            "{}",
            corner.to_degrees()
        );
        // Half the taper is at three quarters of the depth.
        let half = if end == 0 {
            0.5 * mm
        } else {
            own.len_mm - 0.5 * mm
        };
        assert!((piece.depth_at(part, half) - 0.75 * piece.depth_mm).abs() < 1e-9);
    }
}

/// The two margins that face each other across the gap of a ring are on their
/// own sides of its middle, the upright line through the centre, and half the
/// gap from it. Exact but for the corners themselves.
fn apart(piece: &FlouncePiece, part: usize) {
    let p = &piece.parts()[part];
    if p.angle <= PI {
        return;
    }
    let centre = piece.at(part, 0.0, -piece.radius_mm);
    for (s, side) in [(0.0, 1.0), (p.len_mm, -1.0)] {
        let from = piece.at(part, s, -FLOUNCE_INNER_MARGIN_MM);
        let along = (piece.at(part, s, piece.depth_mm) - from).normalize();
        // Away from the ring: the first cut is on the right.
        let away = DVec2::new(along.y, -along.x) * side;
        for across in [0.0, piece.depth_mm + FLOUNCE_INNER_MARGIN_MM + 5.0] {
            let corner = from + along * across + away * FLOUNCE_CUT_MARGIN_MM;
            let x = centre.x + side * (0.5 * FLOUNCE_GAP_MM - 1e-3);
            let turn = orient2d(DVec2::new(x, 0.0), DVec2::new(x, 1.0), corner);
            assert!(turn * side < 0.0, "ring {part}: {corner} at {across}");
        }
    }
}

/// The notches are in order, each on the point of the garment it names.
fn notches(input: &FlounceInput<'_>, piece: &FlouncePiece, part: usize) {
    let p = &piece.parts()[part];
    let all = piece.notches(part);
    let last = all.len() - 1;
    let starts = |j: u32| input.stretches_mm[..j as usize].iter().sum::<f64>();
    let total: f64 = input.stretches_mm.iter().sum();
    assert!(all[0].at_mm == 0.0 && (all[last].at_mm - p.len_mm).abs() < 1e-6);
    for (i, n) in all.iter().enumerate() {
        assert_eq!(n.corner, i == 0 || i == last);
        for o in n.origins {
            let mm = input.stretches_mm[o.stretch as usize];
            assert!(o.along_mm >= 0.0 && o.along_mm <= mm + 1e-6);
            let miss = (starts(o.stretch) + o.along_mm - p.from_mm - n.at_mm).abs();
            assert!(miss < 1e-6 || (miss - total).abs() < 1e-6, "{n:?}");
        }
    }
    for w in all.windows(2) {
        let gap = w[1].at_mm - w[0].at_mm;
        assert!(gap > 0.0 && gap <= FLOUNCE_NOTCH_MM + FLOUNCE_NOTCH_CLEAR_MM + 1e-6);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn a_flounce_is_as_long_as_its_line_and_can_be_cut(
        stretches in prop::collection::vec(2.0..900.0_f64, 1..9),
        closed: bool,
        tapered: [bool; 2],
        depth in 50.0..=150.0_f64,
        fullness in 1.5..=3.0_f64,
        sheet in prop_oneof![Just(a0()), (380.0..900.0_f64, 380.0..900.0_f64).prop_map(DVec2::from)],
    ) {
        let input = FlounceInput {
            stretches_mm: &stretches,
            closed,
            tapered,
            depth_mm: depth,
            fullness,
            sheet_mm: sheet,
        };
        prop_assume!(stretches.iter().sum::<f64>() >= 150.0);
        let piece = make(&input);
        check(&input, &piece);

        // The same bytes from a buffer that held another.
        let mut again = make(&self::input(&[3000.0, 20.0]));
        flounce(&input, &mut again).expect("a flounce");
        prop_assert_eq!(&piece, &again);
        let (mut a, mut b) = (PatternPiece::new(), PatternPiece::new());
        piece.outline(piece.parts().len() - 1, &mut a);
        again.outline(0, &mut b);
        again.outline(piece.parts().len() - 1, &mut b);
        prop_assert_eq!(a, b);
    }
}

/// The four corners of what can be asked, on the sheet of A0, for a line as
/// long as one ring can be and one just longer.
#[test]
fn the_largest_ring_is_right_at_the_corners_of_the_range() {
    for (depth, fullness) in [(50.0, 1.5), (50.0, 3.0), (150.0, 1.5), (150.0, 3.0)] {
        let input = FlounceInput {
            depth_mm: depth,
            fullness,
            ..input(&[5000.0])
        };
        let (mut one, mut two) = (150.0, 5000.0);
        while two - one > 1e-6 {
            let mm = [f64::midpoint(one, two)];
            let piece = make(&FlounceInput {
                stretches_mm: &mm,
                ..input
            });
            if piece.parts().len() == 1 {
                one = mm[0];
            } else {
                two = mm[0];
            }
        }
        for mm in [[one], [two]] {
            let input = FlounceInput {
                stretches_mm: &mm,
                ..input
            };
            let piece = make(&input);
            check(&input, &piece);
            println!(
                "{depth} x{fullness}: {:.1} mm, r {:.1}, x{:.2}, {} rings of {:.4} rad, cuts every {}",
                mm[0],
                piece.radius_mm,
                piece.fullness,
                piece.parts().len(),
                piece.parts()[0].angle,
                piece.snip_step_mm()
            );
        }
    }
}

/// Three lines of the reference garments, printed by `rings_golden` and
/// `tests/golden/abito/expected.json`: the hem of `gonna-ruota`, the neckline
/// and the side of `abito`. 80 mm deep, twice as full, so on a radius of 80.
///
/// By hand: `x = 70`, `d = √5000 = 70.7107`; `g = atan(1/7) + asin(2/d) =
/// 0.141897 + 0.028288 = 0.170185`; `2π − 2g = 5.942815`, 475.4 mm of line for
/// one ring, 473.4 where there are more.
#[test]
fn the_rings_of_three_real_lines() {
    // Name, size, line, whether it closes, rings, angle of each.
    type Row = (&'static str, u32, [f64; 2], bool, usize, f64);
    let rows: [Row; 9] = [
        // 2301.54 / 473.4 = 4.86; / 5 / 80
        ("hem", 38, [1150.77, 1150.77], true, 5, 5.7539),
        // 2415.13 / 473.4 = 5.10; / 6 / 80
        ("hem", 44, [1207.565, 1207.565], true, 6, 5.0315),
        // 2634.39 / 473.4 = 5.56
        ("hem", 54, [1317.195, 1317.195], true, 6, 5.4883),
        // Less than one ring: / 80
        ("neckline", 38, [192.985, 192.985], false, 1, 4.8246),
        ("neckline", 44, [200.63, 200.63], false, 1, 5.0158),
        ("neckline", 54, [203.865, 203.865], false, 1, 5.0966),
        // 662.36 / 473.4 = 1.40; / 2 / 80
        ("side", 38, [122.25, 540.11], false, 2, 4.1398),
        ("side", 44, [119.76, 539.10], false, 2, 4.1179),
        ("side", 54, [119.27, 541.60], false, 2, 4.1304),
    ];
    for (name, size, line, closed, rings, angle) in rows {
        let input = FlounceInput {
            closed,
            ..input(&line)
        };
        let piece = make(&input);
        check(&input, &piece);
        assert_eq!(piece.radius_mm, 80.0);
        assert_eq!(piece.parts().len(), rings, "{name} {size}");
        for part in piece.parts() {
            // A ten-thousandth more for the chords, and the snap of a joint.
            assert!(
                (part.angle - angle).abs() < 0.001,
                "{name} {size}: {part:?}"
            );
        }
    }
}

#[test]
fn the_fullness_drops_where_the_radius_would_be_too_small() {
    let deep = |depth_mm, fullness| {
        make(&FlounceInput {
            depth_mm,
            fullness,
            ..input(&[600.0])
        })
    };
    // 50 / 2 = 25: 35, and 1 + 50 / 35.
    let piece = deep(50.0, 3.0);
    assert_eq!(piece.radius_mm, 35.0);
    assert!((piece.fullness - 2.428_571).abs() < 1e-6);
    // √(4 · 35) = 11.8, and √(4 · 80) = 17.9; 300 is past the longest step.
    assert_eq!(piece.snip_step_mm(), 10.0);
    assert_eq!(deep(80.0, 2.0).snip_step_mm(), 15.0);
    assert_eq!(deep(150.0, 1.5).snip_step_mm(), 20.0);
    assert_eq!(deep(70.0, 3.0).radius_mm, 35.0);
}

/// The side seam of the skirt of `abito` at 44, that comes out of the waist: 80 mm deep, the taper is
/// 160 mm long and the outline has the edges it had.
#[test]
fn a_flounce_comes_out_of_the_waist() {
    let square = FlounceInput {
        closed: false,
        ..input(&[539.1])
    };
    let square_piece = make(&square);
    for (depth_mm, tapered, want) in [
        (80.0, [false, true], [0.0, 160.0]),
        (80.0, [true, true], [160.0, 160.0]),
        (150.0, [true, false], [300.0, 0.0]),
        // One ring, and the two would meet: 539.1 − 30 between them.
        (150.0, [true, true], [254.55, 254.55]),
    ] {
        let input = FlounceInput {
            depth_mm,
            tapered,
            ..square
        };
        let piece = make(&input);
        check(&input, &piece);
        let last = piece.parts().len() - 1;
        let own = [
            piece.parts()[0].taper_mm[0],
            piece.parts()[last].taper_mm[1],
        ];
        for (mm, want) in own.iter().zip(want) {
            assert!((mm - want).abs() < 1e-9, "{own:?}");
        }
        assert_eq!(piece.depth_at(0, 0.0) == 0.0, tapered[0]);
        if depth_mm < 100.0 {
            assert_eq!(piece.parts().len(), square_piece.parts().len());
            for (k, (a, b)) in piece.parts().iter().zip(square_piece.parts()).enumerate() {
                assert_eq!(
                    (a.angle, a.from_mm, a.len_mm),
                    (b.angle, b.from_mm, b.len_mm)
                );
                assert_eq!(piece.notches(k), square_piece.notches(k));
            }
        }
    }
    // Round a closed line there are no ends.
    let round = FlounceInput {
        tapered: [true; 2],
        ..input(&[539.1])
    };
    let bare = input(&[539.1]);
    assert_eq!(make(&round), make(&bare));
}

#[test]
fn a_joint_near_a_seam_is_on_it() {
    // Two rings, the joint at 400.3 and 398.7: 0.3 mm from the seam, 1.3 mm.
    for (line, mark) in [
        ([400.0, 400.6], FlounceMark::Seam),
        ([400.0, 397.4], FlounceMark::Joint),
    ] {
        let input = input(&line);
        let piece = make(&input);
        check(&input, &piece);
        assert_eq!(piece.parts().len(), 2);
        let (before, after) = (piece.notches(0), piece.notches(1));
        let end = before[before.len() - 1];
        assert_eq!(end.mark, mark);
        assert_eq!(end.origins, after[0].origins);
        assert!(end.corner && after[0].corner);
    }
}

#[test]
fn which_ends_are_free() {
    let line = [700.0, 500.0];
    for closed in [true, false] {
        let piece = make(&FlounceInput {
            closed,
            ..input(&line)
        });
        let last = piece.parts().len() - 1;
        assert_eq!(last, 2);
        for k in 0..=last {
            let inner = piece.parts()[k].stretches.len();
            let of = |e| piece.margin_mm(k, e);
            let free = |end: bool| if end && !closed { 5.0 } else { 10.0 };
            assert!((0..inner).all(|e| (of(e) - 10.0).abs() < 1e-12));
            assert_eq!(of(inner), free(k == last));
            assert_eq!(of(inner + 1), 5.0);
            assert_eq!(of(inner + 2), free(k == 0));
            assert_eq!(of(inner + 3), 0.0);
        }
        // Where the line starts: on a closed one, its last stretch too.
        let start = piece.notches(0)[0];
        assert_eq!(start.mark, FlounceMark::End);
        assert_eq!(start.origins[0].stretch, u32::from(closed));
        assert_eq!(start.origins[1].stretch, 0);
    }
    // A notch is cut into the margin, and there is room for it.
    const { assert!(NOTCH_LEN_MM < FLOUNCE_INNER_MARGIN_MM) };
}

/// With the flounce above the line, `s` runs from left to right; the outline
/// shows it hanging, so from right to left.
#[test]
fn the_line_runs_from_right_to_left_on_a_ring_that_hangs() {
    let piece = make(&input(&[300.0]));
    let middle = piece.at(0, 150.0, 0.0);
    assert!(piece.at(0, 100.0, 0.0).x > middle.x && piece.at(0, 200.0, 0.0).x < middle.x);
    assert!(piece.at(0, 150.0, 80.0).y > middle.y);
}

#[test]
fn what_is_refused() {
    let refused = |input: FlounceInput<'_>| {
        // Nothing of the flounce before is left.
        let mut out = make(&self::input(&[600.0]));
        let why = flounce(&input, &mut out).expect_err("refused");
        assert_eq!(out, FlouncePiece::new());
        let mut outline = PatternPiece::new();
        out.outline(0, &mut outline);
        assert!(outline.is_empty() && out.notches(0).is_empty());
        assert_eq!(out.at(0, 1.0, 1.0), DVec2::ZERO);
        assert_eq!(out.grain(0), DVec2::ZERO);
        why
    };
    let ok = input(&[600.0]);
    for line in [
        &[][..],
        &[300.0, 0.0],
        &[300.0, -1.0],
        &[f64::NAN],
        &[f64::INFINITY],
    ] {
        assert_eq!(refused(input(line)), FlounceError::NoLength);
    }
    assert_eq!(refused(input(&[100.0, 49.0])), FlounceError::TooShort);
    let long = [FLOUNCE_LEN_MAX_MM, 1.0];
    assert_eq!(refused(input(&long)), FlounceError::TooLong);
    for (depth_mm, fullness, sheet_mm) in [
        (49.0, 2.0, ok.sheet_mm),
        (151.0, 2.0, ok.sheet_mm),
        (f64::NAN, 2.0, ok.sheet_mm),
        (80.0, 1.4, ok.sheet_mm),
        (80.0, 3.1, ok.sheet_mm),
        (80.0, f64::NAN, ok.sheet_mm),
        (80.0, 2.0, DVec2::ZERO),
        (80.0, 2.0, DVec2::NAN),
    ] {
        let bad = FlounceInput {
            depth_mm,
            fullness,
            sheet_mm,
            ..ok
        };
        assert_eq!(refused(bad), FlounceError::Spec);
    }
    for side in [60.0, 130.0] {
        let small = FlounceInput {
            sheet_mm: DVec2::splat(side),
            ..ok
        };
        assert_eq!(refused(small), FlounceError::DoesNotFit);
    }
}

proptest! {
    /// Joined elsewhere (the garment worn), a flounce has the same shape and the same line: the rings
    /// follow each other with nothing missing, and the ends and the seams are where they were.
    #[test]
    fn a_flounce_joined_elsewhere_is_the_same_flounce(
        stretches in prop::collection::vec(150.0..900.0_f64, 1..5),
        closed in any::<bool>(),
        tapered: [bool; 2],
        joints in prop::collection::vec((0_u32..6, -0.2..1.2_f64), 0..8),
    ) {
        let input = FlounceInput { closed, tapered, ..input(&stretches) };
        let made = make(&input);
        let joints: Vec<FlounceOrigin> = joints.into_iter().map(|(stretch, share)| FlounceOrigin {
            stretch,
            along_mm: share * stretches.get(stretch as usize).copied().unwrap_or(100.0),
        }).collect();
        let mut out = FlouncePiece::new();
        made.joined_at(&joints, &mut out);
        let shape = |p: &FlouncePiece| {
            ([p.radius_mm, p.depth_mm, p.fullness].map(f64::to_bits), p.closed, p.tapered)
        };
        prop_assert_eq!(shape(&out), shape(&made));
        prop_assert!(out.parts().len() <= joints.len() + 1);
        let mut sewn = vec![0.0; stretches.len()];
        let mut outline = PatternPiece::new();
        let mut at = 0.0;
        for (k, part) in out.parts().iter().enumerate() {
            prop_assert!((part.from_mm - at).abs() < 1e-9 && part.len_mm > 0.0);
            at = part.from_mm + part.len_mm;
            out.outline(k, &mut outline);
            tapers(&out, k, &outline);
            for (edge, stretch) in outline.edges.iter().zip(part.stretches.clone()) {
                sewn[stretch as usize] += edge.len_mm;
            }
        }
        let total: f64 = stretches.iter().sum();
        for (mm, asked) in sewn.iter().zip(&stretches) {
            prop_assert!((mm - asked).abs() <= LENGTH_TOL_MM, "{} for {}", mm, asked);
        }
        prop_assert!((at - total).abs() < LENGTH_TOL_MM);
    }

    /// On the joints it has, it is the flounce it was.
    #[test]
    fn a_flounce_joined_where_it_is_does_not_change(
        stretches in prop::collection::vec(150.0..900.0_f64, 1..5),
        closed in any::<bool>(),
        tapered: [bool; 2],
    ) {
        let input = FlounceInput { closed, tapered, ..input(&stretches) };
        let made = make(&input);
        let joints: Vec<FlounceOrigin> = made.parts().iter().skip(1).map(|p| {
            let mut left = p.from_mm;
            let mut stretch = 0;
            while left >= stretches[stretch] - 1e-9 {
                left -= stretches[stretch];
                stretch += 1;
            }
            FlounceOrigin { stretch: u32::try_from(stretch).unwrap(), along_mm: left.max(0.0) }
        }).collect();
        let mut out = FlouncePiece::new();
        made.joined_at(&joints, &mut out);
        prop_assert_eq!(out.parts().len(), made.parts().len());
        let (mut a, mut b) = (PatternPiece::new(), PatternPiece::new());
        for k in 0..made.parts().len() {
            made.outline(k, &mut a);
            out.outline(k, &mut b);
            prop_assert_eq!(a.points.len(), b.points.len());
            for (p, q) in a.points.iter().zip(&b.points) {
                prop_assert!(p.distance(*q) < LENGTH_TOL_MM, "{} {}", p, q);
            }
            prop_assert!(simple(&b.points));
        }
    }
}
