//! The collar ([`mou_pattern::collar`]): what the plan asks of it (`docs/plans/M10-colletto.md`, T2), on necklines made
//! at random, on those of `camicetta` and on a strip cut by [`waistband`].

#![allow(clippy::float_cmp)]

mod band_common;

use band_common::{Cut, Panel, Skirt};
use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::band::{
    BandError, BandInput, BandMark, BandNotch, BandOrigin, BandPart, BandPiece, BandSpec, waistband,
};
use mou_pattern::collar::{
    BACK_MIN_MM, COLLAR_BUTTON_MAX_MM, CollarError, CollarInput, CollarPart, CollarPiece,
    FALL_DROP_MM, FALL_MAX_MM, FALL_MIN_MM, FRONT_ARC_MM, POINT_MM, POINT_OUT_MM, STAND_MM,
    STAND_RISE_MM, collar,
};
use mou_pattern::outline::{CentreKind, PatternPiece, fold_line};
use mou_pattern::rings::Place;
use mou_pattern::sheet::CentreSide;
use proptest::prelude::*;

/// What two lengths that are sewn to each other may differ by, mm.
const SEWN_TOL_MM: f64 = 0.01;

/// What an arc loses to its chords, mm.
const ARC_TOL_MM: f64 = 0.001;

/// Radius of the sewn arc of the stand, mm: `120 / t` with `(1 − cos t) / t =
/// 1 / 8`, solved by bisection apart.
const RADIUS_MM: f64 = 477.478_8;

const PARTS: [CollarPart; 2] = [CollarPart::Stand, CollarPart::Fall];

/// The strip of a neckline `ring` mm long with a lap of `lap` at each end and
/// seams at `seams` from the centre front, on both sides.
fn strip(ring: f64, lap: f64, seams: &[f64]) -> BandPiece {
    let origin = BandOrigin {
        piece: 0,
        edge: 0,
        place: Place::default(),
        along_mm: 0.0,
    };
    let mut marks = vec![(0.0, BandMark::Opening)];
    let mut sorted = seams.to_vec();
    sorted.sort_by(f64::total_cmp);
    marks.extend(sorted.iter().map(|&s| (s, BandMark::Seam(1))));
    marks.push((0.5 * ring, BandMark::Centre(CentreSide::Back)));
    marks.extend(sorted.iter().rev().map(|&s| (ring - s, BandMark::Seam(1))));
    marks.push((ring, BandMark::Opening));
    let mut out = BandPiece::new();
    out.height_mm = 40.0;
    out.ring_mm = ring;
    out.lap_mm = lap;
    // Flush, `waistband` still laps one end by 30 mm: not of this collar.
    out.overlap_mm = if lap > 0.0 { 2.0 * lap } else { 30.0 };
    out.parts.push(BandPart {
        from_mm: 0.0,
        len_mm: ring + out.overlap_mm,
        notches: 0..u32::try_from(marks.len()).expect("few"),
    });
    out.notches.extend(marks.iter().map(|&(s, mark)| BandNotch {
        at_mm: s + lap,
        mark,
        corner: s + lap == 0.0,
        origins: [origin; 2],
    }));
    out
}

fn input(band: &BandPiece) -> CollarInput<'_> {
    CollarInput {
        band,
        fall_mm: 45.0,
        button_mm: None,
    }
}

fn make(i: &CollarInput<'_>) -> CollarPiece {
    let mut out = CollarPiece::new();
    collar(i, &mut out).expect("a collar");
    out
}

fn outline(piece: &CollarPiece, part: CollarPart) -> PatternPiece {
    let mut out = PatternPiece::new();
    piece.outline(part, &mut out);
    out
}

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Whether two segments have a point in common, exactly.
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

/// Whether the outline is closed, simple and the right way round.
fn simple(piece: &PatternPiece) -> bool {
    let p = &piece.points;
    let n = p.len() - 1;
    let clear = (0..n).all(|i| {
        p[i] != p[i + 1]
            && (i + 2..n).all(|j| (i == 0 && j == n - 1) || !meet(p[i], p[i + 1], p[j], p[j + 1]))
    });
    p[0] == p[n] && clear && piece.signed_area() < 0.0
}

/// What holds for every outline of the garment.
fn check_piece(piece: &PatternPiece) {
    assert!(simple(piece));
    assert_eq!(piece.edges.len(), 4);
    let mut from = 0;
    for (k, e) in piece.edges.iter().enumerate() {
        assert_eq!(e.line.start, from, "edge {k} starts where the last ended");
        from = e.line.end - 1;
        assert!((e.len_mm - length(piece.edge_points(k))).abs() < 1e-9);
    }
    assert_eq!(from as usize, piece.points.len() - 1);
    let (low, high) = piece
        .points
        .iter()
        .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| {
            (a.min(*p), b.max(*p))
        });
    assert_eq!([low, high], piece.bbox);
    assert_eq!(low, DVec2::ZERO);
    // Upright on the fold, with nothing beyond it.
    let kinds = [None, Some(CentreKind::Fold), None, None];
    let fold = fold_line(piece, &kinds).expect("a fold").expect("one");
    assert_eq!(fold.dir(), DVec2::new(0.0, -1.0));
    assert_eq!(piece.grain[0].x, piece.grain[1].x);
    assert!(piece.grain[0].y > piece.grain[1].y);
    assert!(piece.label_room_mm > 10.0, "{}", piece.label_room_mm);
}

prop_compose! {
    fn necks()(
        whole in 280.0..=700.0_f64,
        lap in prop_oneof![Just(0.0), 0.0..=30.0_f64, 15.0..=30.0_f64],
        shares in prop::collection::vec(0.05..0.95_f64, 0..4),
    ) -> (BandPiece, Vec<f64>) {
        let ring = whole - 2.0 * lap;
        let seams: Vec<f64> = shares.iter().map(|s| 0.5 * s * ring).collect();
        (strip(ring, lap, &seams), seams)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// The three lengths, the notches and the shape, whatever the neckline.
    #[test]
    fn the_three_seams_are_as_long(
        (band, seams) in necks(),
        fall_mm in FALL_MIN_MM..=FALL_MAX_MM,
    ) {
        let i = CollarInput { fall_mm, ..input(&band) };
        let piece = make(&i);
        let [stand, fall] = PARTS.map(|part| outline(&piece, part));
        check_piece(&stand);
        check_piece(&fall);
        let lap = band.lap_mm;
        // The stand is the neckline and its two laps.
        let sewn = 2.0 * stand.edges[0].len_mm;
        prop_assert!((sewn - (band.ring_mm + 2.0 * lap)).abs() < ARC_TOL_MM);
        // The fall is the upper edge of the stand between the centres.
        let top = piece.top_mm();
        prop_assert!((2.0 * stand.edges[2].len_mm - top).abs() < 1e-9);
        prop_assert!((2.0 * fall.edges[0].len_mm - top).abs() < SEWN_TOL_MM);
        let want = band.ring_mm + 2.0 * lap - 2.0 * FRONT_ARC_MM
            + 2.0 * (FRONT_ARC_MM - lap) * (RADIUS_MM - STAND_MM) / RADIUS_MM;
        prop_assert!((top - want).abs() < 2.0 * ARC_TOL_MM, "{top} for {want}");

        // The notches of half the strip on the sewn edge, at the same distance.
        let on = |part, edge| -> Vec<_> {
            piece.notches(part).iter().filter(|n| n.edge == edge).copied().collect()
        };
        let own = on(CollarPart::Stand, 0);
        let half: Vec<_> = band.notches[..seams.len() + 2].to_vec();
        prop_assert_eq!(own.len(), half.len());
        for (a, b) in own.iter().zip(&half) {
            prop_assert_eq!(a.at_mm, b.at_mm);
        }
        prop_assert_eq!(own[0].mark, BandMark::Centre(CentreSide::Front));
        prop_assert_eq!(own[own.len() - 1].mark, BandMark::Centre(CentreSide::Back));
        // At the same place on the two edges sewn to each other.
        let (upper, neck) = (on(CollarPart::Stand, 2), on(CollarPart::Fall, 0));
        prop_assert_eq!(upper.len(), own.len());
        prop_assert_eq!(neck.len(), own.len());
        for (a, b) in upper.iter().zip(&neck) {
            prop_assert!((0.5 * top - a.at_mm - b.at_mm).abs() < 1e-9);
            prop_assert_eq!((a.mark, a.corner), (b.mark, b.corner));
        }
        // From the centre front to the centre back.
        prop_assert_eq!(neck[0].at_mm, 0.0);
        prop_assert!((neck[neck.len() - 1].at_mm - 0.5 * top).abs() < 1e-9);
        prop_assert!(neck.windows(2).all(|w| w[0].at_mm <= w[1].at_mm));

        // The fall covers the seam of the stand everywhere, and is what is
        // asked at the back and the point at the front.
        for k in 0..=200_u32 {
            let deep = piece.fall_at(top * f64::from(k) / 200.0);
            prop_assert!(deep >= STAND_MM + 10.0, "{deep} at {k}");
        }
        prop_assert!((piece.fall_at(0.0) - POINT_MM).abs() < 1e-9);
        prop_assert!((piece.fall_at(top) - POINT_MM).abs() < 1e-9);
        prop_assert_eq!(piece.fall_at(0.5 * top), fall_mm);
    }

    /// Two necklines with the same lap have the same front, to the bit: the
    /// first 120 mm of the sewn edge and all that is before the straight part.
    #[test]
    fn the_front_does_not_change_with_the_size(
        a in 280.0..=700.0_f64,
        b in 280.0..=700.0_f64,
        lap in 0.0..=30.0_f64,
        fall_mm in FALL_MIN_MM..=FALL_MAX_MM,
    ) {
        let bands = [a, b].map(|whole| strip(whole - 2.0 * lap, lap, &[]));
        let pieces = [&bands[0], &bands[1]]
            .map(|band| make(&CollarInput { fall_mm, ..input(band) }));
        for part in PARTS {
            let [one, other] = [&pieces[0], &pieces[1]].map(|p| outline(p, part));
            prop_assert_eq!(one.points.len(), other.points.len());
            let back = one.edges[0].line.end - 1..=one.edges[2].line.start;
            for (k, (p, q)) in (0..).zip(one.points.iter().zip(&other.points)) {
                if !back.contains(&k) {
                    prop_assert_eq!(p, q, "point {}", k);
                }
            }
        }
    }
}

/// The curves by hand: the stand curves up to the front and in to the neck, the
/// neck edge of the fall the other way, and the point is where it is asked.
#[test]
fn the_curves_go_opposite_ways() {
    let band = strip(426.2, 15.0, &[110.0]);
    let piece = make(&input(&band));
    let [stand, fall] = PARTS.map(|part| outline(&piece, part));
    let ends = |p: &PatternPiece, edge: usize| {
        let line = p.edge_points(edge);
        (line[0], line[line.len() - 1])
    };
    // y is down. The sewn edge rises to the front by 15, the neck edge of the
    // fall drops by 20.
    let (front, back) = ends(&stand, 0);
    assert!((back.y - front.y - STAND_RISE_MM).abs() < 1e-9);
    let (front, back) = ends(&fall, 0);
    assert!((front.y - back.y - FALL_DROP_MM).abs() < 1e-9);
    // One bends always one way, the other always the other.
    let bends = |p: &PatternPiece| -> Vec<f64> {
        let line = p.edge_points(0);
        let turns = line.windows(3).map(|w| orient2d(w[0], w[1], w[2]));
        turns.filter(|t| t.abs() > 1e-6).collect()
    };
    let (stand_bends, fall_bends) = (bends(&stand), bends(&fall));
    assert!(stand_bends.len() > 50 && fall_bends.len() > 40);
    let sign = stand_bends[0].signum();
    assert!(stand_bends.iter().all(|t| t.signum() == sign));
    assert!(fall_bends.iter().all(|t| t.signum() == -sign));

    let (point, centre) = ends(&fall, 3);
    assert!((point.distance(centre) - POINT_MM).abs() < 1e-9);
    assert!((centre.x - point.x - POINT_OUT_MM).abs() < 1e-9);
    // The outer edge is longer than the neck one, or it could not turn over.
    assert!(fall.edges[2].len_mm > fall.edges[0].len_mm + 10.0);
    // The end of the stand leans in to the back: its top is shorter.
    assert!(piece.top_mm() < 426.2 - 10.0);
}

/// The nine sizes of `camicetta` with a button of 12 mm, its neckline as in
/// `crates/mou-core/tests/entry_golden.rs` and a lap of 15 mm. By hand:
/// `U = S − 240 + 2 · 105 · (R − 30) / R`.
#[test]
fn the_necklines_of_the_blouse() {
    let table = [
        (411.8, 441.8, 398.606),
        (419.8, 449.8, 406.606),
        (424.7, 454.7, 411.506),
        (426.2, 456.2, 413.006),
        (427.7, 457.7, 414.506),
        (429.0, 459.0, 415.806),
        (429.8, 459.8, 416.606),
        (430.5, 460.5, 417.306),
        (431.3, 461.3, 418.106),
    ];
    for (ring, sewn, top) in table {
        let band = strip(ring, 15.0, &[110.0]);
        let piece = make(&CollarInput {
            button_mm: Some(12.0),
            ..input(&band)
        });
        let [stand, fall] = PARTS.map(|part| outline(&piece, part));
        assert!((2.0 * stand.edges[0].len_mm - sewn).abs() < SEWN_TOL_MM);
        assert!(
            (piece.top_mm() - top).abs() < SEWN_TOL_MM,
            "{ring}: {}",
            piece.top_mm()
        );
        assert!((2.0 * fall.edges[0].len_mm - top).abs() < SEWN_TOL_MM);
    }
}

/// The buttonhole is where those of the front are and inside the stand, the
/// button on the centre front, both at half the height.
#[test]
fn the_button_is_on_the_centre_front() {
    let band = strip(426.2, 15.0, &[]);
    let with = |button_mm| {
        make(&CollarInput {
            button_mm,
            ..input(&band)
        })
    };
    let piece = with(Some(12.0));
    let stand = outline(&piece, CollarPart::Stand);
    let [inner, past] = piece.hole().expect("a buttonhole");
    let button = piece.button().expect("a button");
    assert!((inner.distance(past) - 15.0).abs() < 0.01);
    assert!((button.distance(past) - 3.0).abs() < 0.01);
    assert!(past.x < button.x && button.x < inner.x);
    // The centre front goes from the notch of the sewn edge to the end of the
    // upper one: the button is half way.
    let mut left = piece.notches(CollarPart::Stand)[0].at_mm;
    let foot = stand
        .edge_points(0)
        .windows(2)
        .find_map(|w| {
            let step = w[0].distance(w[1]);
            let here = (left <= step).then(|| w[0].lerp(w[1], left / step));
            left -= step;
            here
        })
        .expect("on the edge");
    let head = stand.edge_points(2).last().copied().expect("a top");
    assert!((foot.distance(head) - STAND_MM).abs() < 0.01);
    assert!(button.distance(foot.midpoint(head)) < 0.01);
    let clear = |p: DVec2| {
        let far = |w: &[DVec2]| {
            let d = w[1] - w[0];
            let t = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            p.distance(w[0] + d * t)
        };
        stand
            .points
            .windows(2)
            .map(far)
            .fold(f64::INFINITY, f64::min)
    };
    for p in [inner, past, button] {
        assert!(clear(p) > 10.0, "{p} is {} from the edge", clear(p));
    }
    assert_eq!(with(None).hole(), None);
    assert_eq!(with(None).button(), None);
}

/// A flush collar has square corners and starts at the end of the stand; the
/// strip `waistband` cuts for it laps one end only, which is not read.
#[test]
fn a_flush_collar_has_a_square_corner() {
    let band = strip(420.0, 0.0, &[100.0]);
    let piece = make(&input(&band));
    let stand = outline(&piece, CollarPart::Stand);
    assert_eq!(stand.edge_points(3).len(), 2, "one straight end");
    assert!((stand.edges[3].len_mm - STAND_MM).abs() < 1e-9);
    assert!((2.0 * stand.edges[0].len_mm - 420.0).abs() < ARC_TOL_MM);
    assert!(piece.notches(CollarPart::Stand)[0].corner);
}

/// Both pieces take their margins of 10 mm, and fit on a sheet of A4 at the
/// largest size of `camicetta`.
#[test]
fn the_pieces_take_their_margins_and_an_a4() {
    let band = strip(431.3, 15.0, &[110.0]);
    let piece = make(&input(&band));
    for part in PARTS {
        let half = outline(&piece, part);
        let mut line = CutLine::default();
        let margins = Allowances {
            widths: &[10.0, 0.0, 10.0, 10.0],
            centre_x: f64::NAN,
            centre: &[],
        };
        cut_line(
            &half,
            margins,
            &mut AllowanceWorkspace::default(),
            &mut line,
        )
        .expect("a cutting line");
        let size = line.bbox[1] - line.bbox[0];
        // A4 across, less 10 mm all round.
        assert!(size.x < 277.0 && size.y < 190.0, "{part:?} {size}");
    }
}

#[test]
fn what_gets_no_collar_says_why() {
    let good = strip(426.2, 15.0, &[110.0]);
    let refused = |i: CollarInput<'_>| {
        let mut out = make(&input(&good));
        let done = collar(&i, &mut out);
        assert_eq!(out, CollarPiece::new(), "a refusal leaves nothing");
        done.expect_err("no collar")
    };
    for fall_mm in [39.9, 60.1, f64::NAN] {
        let i = CollarInput {
            fall_mm,
            ..input(&good)
        };
        assert_eq!(refused(i), CollarError::Spec);
    }
    for mm in [0.0, COLLAR_BUTTON_MAX_MM + 0.1, f64::NAN] {
        let i = CollarInput {
            button_mm: Some(mm),
            ..input(&good)
        };
        assert_eq!(refused(i), CollarError::Spec, "a button of {mm}");
    }
    // A button with nothing under it.
    let flush = strip(426.2, 0.0, &[]);
    let i = CollarInput {
        button_mm: Some(12.0),
        ..input(&flush)
    };
    assert_eq!(refused(i), CollarError::Spec);
    let short = strip(2.0 * (FRONT_ARC_MM + BACK_MIN_MM) - 30.1, 15.0, &[]);
    assert_eq!(refused(input(&short)), CollarError::Short);
    let mut unknown = good.clone();
    unknown.ring_mm = f64::NAN;
    assert_eq!(refused(input(&unknown)), CollarError::Short);
    assert_eq!(refused(input(&BandPiece::new())), CollarError::Spec);

    // Over a fly it goes past one end only.
    let mut one = good.clone();
    one.overlap_mm = 15.0;
    assert_eq!(refused(input(&one)), CollarError::Spec);
    // In two parts.
    let mut two = good.clone();
    two.parts.push(good.parts[0].clone());
    assert_eq!(refused(input(&two)), CollarError::Spec);
    // A closed neckline starts at the back.
    let mut closed = good.clone();
    for n in &mut closed.notches {
        n.mark = match n.mark {
            BandMark::Opening => BandMark::Centre(CentreSide::Back),
            BandMark::Centre(_) => BandMark::Centre(CentreSide::Front),
            other => other,
        };
    }
    assert_eq!(refused(input(&closed)), CollarError::Shape);
    // One shoulder farther than the other.
    let mut uneven = good.clone();
    uneven.notches[1].at_mm += 1.0;
    assert_eq!(refused(input(&uneven)), CollarError::Shape);
}

fn neckline(back: CentreKind) -> Cut {
    let panel = |waist, dart, gather| Panel {
        waist,
        flare: 100.0,
        dart,
        gather,
    };
    Skirt {
        // The front to the shoulder with a dart, the back gathered.
        panels: vec![panel(120.0, 8.0, 1.0), panel(160.0, 0.0, 1.6)],
        front: CentreKind::Open,
        back,
    }
    .cut()
}

fn cut(cut: &Cut, ring: usize, spec: &BandSpec) -> Result<BandPiece, BandError> {
    let (pieces, sides) = (cut.pieces(), cut.sides());
    let input = BandInput {
        table: &cut.table,
        pieces: &pieces,
        sides: &sides,
        unopened: &[],
        rings: &cut.rings,
        ring,
    };
    let mut out = BandPiece::new();
    waistband(&input, spec, &mut out).map(|()| out)
}

/// From the garment to the collar: `waistband` starts at the centre front, laps
/// both ends and says where the shoulder and the centre back are.
#[test]
fn the_strip_of_a_buttoned_neckline_becomes_a_collar() {
    let ring_mm = 2.0 * (120.0 + 160.0 / 1.6);
    for back in [CentreKind::Fold, CentreKind::Seam] {
        let garment = neckline(back);
        for lap_mm in [0.0, 15.0, 22.4] {
            let spec = BandSpec {
                lap_mm,
                ..BandSpec::default()
            };
            let band = cut(&garment, garment.ring_of(2), &spec).expect("a strip");
            let piece = make(&input(&band));
            assert_eq!(band.past_both(), lap_mm > 0.0);
            let stand = outline(&piece, CollarPart::Stand);
            let sewn = 2.0 * stand.edges[0].len_mm;
            assert!((sewn - ring_mm - 2.0 * lap_mm).abs() < ARC_TOL_MM);
            let at: Vec<f64> = piece.notches(CollarPart::Stand)[..3]
                .iter()
                .map(|n| n.at_mm - lap_mm)
                .collect();
            let want = [0.0, 120.0, 220.0];
            assert!(at.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9));
        }
    }
    // Open at the back too, the strip starts there: not a shirt collar.
    let garment = neckline(CentreKind::Open);
    let band = cut(&garment, garment.ring_of(2), &BandSpec::default()).expect("a strip");
    let mut out = CollarPiece::new();
    assert_eq!(collar(&input(&band), &mut out), Err(CollarError::Shape));
}

/// The same bytes whatever the buffers held.
#[test]
fn the_buffers_leave_no_trace() {
    let bands = [strip(300.0, 0.0, &[]), strip(640.0, 28.0, &[90.0, 200.0])];
    let mut out = CollarPiece::new();
    for band in [&bands[0], &bands[1], &bands[0]] {
        collar(&input(band), &mut out).expect("a collar");
        assert_eq!(out, make(&input(band)));
    }
}

proptest! {
    /// The lines across the fall start on its neck edge as far apart as asked and end on its outer
    /// one; the two halves are mirror images; the neckline under them never goes back.
    #[test]
    fn the_lines_across_the_fall(
        ring in 320.0..520.0_f64,
        lap in 10.0..20.0_f64,
        share in 0.0..1.0_f64,
        fall_mm in FALL_MIN_MM..FALL_MAX_MM,
    ) {
        let band = strip(ring, lap, &[0.2 * ring]);
        let piece = make(&CollarInput { fall_mm, ..input(&band) });
        let top = piece.top_mm();
        let at = share * top;
        let (line, other) = (piece.ruling(at), piece.ruling(top - at));
        prop_assert!((line.sewn_mm - other.sewn_mm).abs() < 1e-9);
        prop_assert!((line.neck.y - other.neck.y).abs() < 1e-9);
        let middle = piece.ruling(0.5 * top).neck.x;
        prop_assert!((line.neck.x + other.neck.x - 2.0 * middle).abs() < 1e-6);
        prop_assert!((line.neck.distance(line.outer) - piece.fall_at(at)).abs() < 1e-6);
        // A little further on: no further than along the edge, and hardly less.
        let step = 0.5_f64.min(top - at);
        let next = piece.ruling(at + step);
        let gone = next.neck.distance(line.neck);
        prop_assert!(gone <= step + 1e-9 && gone >= 0.999 * step, "{gone} of {step}");
        let near = |a: f64| a.min(top - a);
        let onward = (near(at + step) - near(at)) * (next.sewn_mm - line.sewn_mm);
        prop_assert!(onward >= 0.0);
        // The centre back of the neckline is under that of the fall.
        prop_assert!((piece.ruling(0.5 * top).sewn_mm - 0.5 * ring).abs() < SEWN_TOL_MM);
        prop_assert!(piece.ruling(0.0).sewn_mm.abs() < 1e-9);
        prop_assert!(piece.ruling(0.0).from_front_mm.iter().all(|d| *d < 1e-9));
    }

    /// The stand is whole but for its round corners, and never higher.
    #[test]
    fn the_height_of_the_stand(lap in 10.0..20.0_f64, along in -5.0..200.0_f64) {
        let piece = make(&input(&strip(400.0, lap, &[80.0])));
        let (here, further) = (piece.stand_at(along), piece.stand_at(along + 1.0));
        prop_assert!(here > 0.0 && here <= further && further <= STAND_MM);
        prop_assert!(along < lap || here == STAND_MM);
    }
}
