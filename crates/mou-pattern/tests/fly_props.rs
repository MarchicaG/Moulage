//! The fly ([`mou_pattern::fly`]): what the plan asks of its facing, its
//! shield and its topstitching (`docs/plans/M8-patta.md`, T2), on fronts made
//! by hand and on the reference trousers at the nine sizes.
//!
//! Which way round the facing is, is proved by sewing it: see [`sew`].

mod fly_common;

use fly_common::{Front, mirrored, piece, trousers};
use glam::DVec2;
use mou_math::orient2d;
use mou_pattern::fly::{
    FLY_BELOW_MM, FLY_BENT_MM, FLY_FREE_EDGE, FLY_LENGTH_TOL_MM, FLY_SHIELD_BELOW_MM,
    FLY_SHIELD_MM, FLY_STITCH_BELOW_MM, FLY_STITCH_MM, FLY_WIDTH_MM, FlyError, FlyInput,
    FlyWorkspace, fly_facing, fly_shield, fly_stitch, sewn_from_top, straight_run_mm, waist_edge,
};
use mou_pattern::outline::PatternPiece;
use proptest::prelude::*;

/// What a sewn point may miss the one it is sewn to by, mm.
const MEETS_MM: f64 = 0.01;

/// The topstitching is at least this far from the free edge of the facing, mm.
const CAUGHT_MM: f64 = 5.0;

fn make(input: &FlyInput<'_>) -> Result<PatternPiece, FlyError> {
    let mut out = PatternPiece::new();
    fly_facing(input, &mut FlyWorkspace::new(), &mut out).map(|()| out)
}

/// The four ways a front can be given: `front` (centre at edge 0, from the
/// waist down) or its mirror image, with either of the two lying over.
fn four(front: &PatternPiece) -> Vec<(PatternPiece, u32, bool, bool)> {
    let last = u32::try_from(front.edges.len() - 1).expect("a few edges");
    let mut out = Vec::new();
    for over_is_copy in [true, false] {
        out.push((front.clone(), 0, true, over_is_copy));
        out.push((mirrored(front), last, false, over_is_copy));
    }
    out
}

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn off(line: &[DVec2], p: DVec2) -> f64 {
    let to = |w: &[DVec2]| {
        let d = w[1] - w[0];
        let part = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        (w[0] + d * part).distance(p)
    };
    line.windows(2).map(to).fold(f64::INFINITY, f64::min)
}

/// Whether `p` is in `piece`, or outside it by no more than `slack`.
fn covered(piece: &PatternPiece, p: DVec2, slack: f64) -> bool {
    let mut inside = false;
    for w in piece.points.windows(2) {
        if (w[0].y > p.y) != (w[1].y > p.y) {
            let x = w[0].x + (w[1].x - w[0].x) * (p.y - w[0].y) / (w[1].y - w[0].y);
            inside ^= x > p.x;
        }
    }
    inside || off(&piece.points, p) <= slack
}

/// The end of a line that is the higher one on the table, first.
fn from_the_top(line: &[DVec2]) -> Vec<DVec2> {
    let mut line = line.to_vec();
    if line[0].y > line[line.len() - 1].y {
        line.reverse();
    }
    line
}

/// Lays the paper `facing` on the front that lies over as it is sewn, and
/// gives it there: that front and the facing on it, seen from above.
///
/// Only what hands can do: the front lies right side up; the facing, cut right
/// side up, is **turned over** (one reflection, any axis) and then slid and
/// turned on the table until the ends of its sewn edge are on the waist and on
/// the end of the opening. Nothing is asked of [`mou_pattern::fly`] but the
/// piece itself and which edge is sewn. Last, how far it was turned to get
/// there, radians.
fn sew(input: &FlyInput<'_>, facing: &PatternPiece) -> (PatternPiece, PatternPiece, f64) {
    let (over, edge) = if input.over_is_copy {
        let last = input.outline.edges.len() - 1;
        (mirrored(input.outline), last - input.edge as usize)
    } else {
        (input.outline.clone(), input.edge as usize)
    };
    let centre = from_the_top(over.edge_points(edge));
    let (from, to) = (centre[0], point_at(&centre, input.open_mm[1]));

    let mut laid = mirrored(facing);
    let sewn = from_the_top(laid.edge_points(laid.edges.len() - 1));
    let (own_from, own_to) = (sewn[0], sewn[sewn.len() - 1]);
    // The turn that takes one chord to the other, as a complex number.
    let (a, b) = (own_to - own_from, to - from);
    let turn = DVec2::new(a.dot(b), a.perp_dot(b)).normalize();
    for p in &mut laid.points {
        *p = from + turn.rotate(*p - own_from);
    }
    (over, laid, turn.to_angle())
}

fn point_at(line: &[DVec2], mm: f64) -> DVec2 {
    let mut run = 0.0;
    for w in line.windows(2) {
        let len = w[0].distance(w[1]);
        if run + len >= mm {
            return w[0] + (w[1] - w[0]) * ((mm - run) / len);
        }
        run += len;
    }
    panic!("the line is shorter than {mm} mm");
}

/// How far the facing, sewn, is from lying on the front that lies over: the
/// farthest any of its points is from where the front has it, mm.
fn misfit(input: &FlyInput<'_>, facing: &PatternPiece) -> f64 {
    let (over, laid, _) = sew(input, facing);
    let n = over.edges.len();
    let edge = if input.over_is_copy {
        n - 1 - input.edge as usize
    } else {
        input.edge as usize
    };
    let centre = from_the_top(over.edge_points(edge));
    let mut worst = 0.0_f64;
    // The sewn edge on the centre, the same way down at the same rate.
    let sewn = from_the_top(laid.edge_points(laid.edges.len() - 1));
    let mut run = 0.0;
    for (k, p) in sewn.iter().enumerate() {
        if k > 0 {
            run += sewn[k - 1].distance(*p);
        }
        let mm = run.min(input.open_mm[1]);
        worst = worst.max(p.distance(point_at(&centre, mm)));
    }
    // The rest on the front, and the waist on its waist.
    for p in &laid.points {
        if !covered(&over, *p, 0.0) {
            worst = worst.max(off(&over.points, *p));
        }
    }
    let waist = laid.edges.len() - 1 - waist_edge(input.top_first, input.over_is_copy) as usize;
    for p in laid.edge_points(waist) {
        worst = worst.max(off(&over.points, *p));
    }
    worst
}

/// Everything asked of the facing of `input` and of its topstitching.
fn check(input: &FlyInput<'_>, facing: &PatternPiece) {
    let front = input.outline;
    let open = input.open_mm[1];

    // Four edges, one after the other, the sewn one as long as the opening.
    assert_eq!(facing.edges.len(), 4);
    assert_eq!(facing.points.first(), facing.points.last());
    assert_eq!(facing.rim_at.len(), facing.points.len());
    for k in 0..4 {
        let line = facing.edge_points(k);
        assert_eq!(line.last(), facing.edge_points((k + 1) % 4).first());
        assert!((facing.edges[k].len_mm - length(line)).abs() < 1e-9);
    }
    let sewn = facing.edge_points(0);
    assert!((length(sewn) - open).abs() <= FLY_LENGTH_TOL_MM);
    let down = sewn_from_top(input.top_first, input.over_is_copy);
    assert_eq!(sewn[0].y < sewn[sewn.len() - 1].y, down);
    let waist = waist_edge(input.top_first, input.over_is_copy);
    let below = facing.edge_points(4 - waist as usize);
    assert!((length(below) - FLY_BELOW_MM).abs() <= FLY_LENGTH_TOL_MM);

    // A simple polygon the right way round, decided exactly.
    simple(facing);

    // Sewn, it lies on the front that lies over.
    let miss = misfit(input, facing);
    assert!(miss <= MEETS_MM, "off by {miss} mm");
    // Without a turn: its grain, upright, is on that of the front.
    assert!(sew(input, facing).2.abs() < 1e-6, "the grain is off");

    // The strip of the front, back in its frame: from the plan, the mirror
    // image of the facing on the front that lies over.
    let (mut strip, axis) = (facing.points.clone(), top_of(input).x);
    let mut middle = facing.label_at;
    if !input.over_is_copy {
        for p in strip.iter_mut().chain([&mut middle]) {
            p.x = 2.0 * axis - p.x;
        }
    }
    let line = from_the_top(front.edge_points(input.edge as usize));
    let along = (point_at(&line, open) - line[0]).normalize();
    let into = along.perp() * along.perp().dot(middle - line[0]).signum();
    let widest = strip.iter().map(|p| (*p - line[0]).dot(into));
    let widest = widest.fold(f64::NEG_INFINITY, f64::max);
    assert!((widest - FLY_WIDTH_MM).abs() < 1e-9, "{widest} mm wide");

    // The topstitching: from the waist to the centre, on the facing, and well
    // inside its free edge.
    let mut stitch = vec![DVec2::NAN; 3];
    fly_stitch(input, &mut stitch);
    let (first, last) = (stitch[0], stitch[stitch.len() - 1]);
    assert!(off(&front.points, first) < 1e-9);
    assert!(((first - line[0]).dot(into) - FLY_STITCH_MM).abs() < 1e-9);
    assert!(last.distance(point_at(&line, open + FLY_STITCH_BELOW_MM)) < 1e-9);
    let mut on_front = facing.clone();
    on_front.points.clone_from(&strip);
    let free = facing.edges[FLY_FREE_EDGE as usize].line.clone();
    let free = &strip[free.start as usize..free.end as usize];
    for w in stitch.windows(2) {
        assert!(w[0].distance(w[1]) > 1e-6, "two stitches in one point");
        for k in 0..=20 {
            let p = w[0].lerp(w[1], f64::from(k) / 20.0);
            assert!(covered(&on_front, p, 1e-6), "{p} is off the facing");
            assert!(off(free, p) >= CAUGHT_MM, "{p} is near the free edge");
        }
    }

    // The name and the grain, upright as on the front.
    assert!(covered(facing, facing.label_at, 0.0));
    assert!(off(&facing.points, facing.label_at) >= facing.label_room_mm - 1e-9);
    let [low, high] = facing.grain;
    assert!(low.x.to_bits() == high.x.to_bits() && low.y > high.y);
    assert!(covered(facing, low, 0.0) && covered(facing, high, 0.0));
    for p in &facing.points {
        assert!(p.cmpge(facing.bbox[0]).all() && p.cmple(facing.bbox[1]).all());
    }
}

/// The upper end of the centre of `input`.
fn top_of(input: &FlyInput<'_>) -> DVec2 {
    from_the_top(input.outline.edge_points(input.edge as usize))[0]
}

fn simple(piece: &PatternPiece) {
    let apart = |x: f64, y: f64| (x > 0.0 && y > 0.0) || (x < 0.0 && y < 0.0);
    let ring = &piece.points[..piece.points.len() - 1];
    let count = ring.len();
    assert!(piece.signed_area() < 0.0);
    for i in 0..count {
        let (a, b) = (ring[i], ring[(i + 1) % count]);
        assert_ne!(a, b);
        for j in i + 2..count {
            let (c, d) = (ring[j], ring[(j + 1) % count]);
            let boxes = a.max(b).cmpge(c.min(d)).all() && c.max(d).cmpge(a.min(b)).all();
            let meet = boxes
                && !apart(orient2d(a, b, c), orient2d(a, b, d))
                && !apart(orient2d(c, d, a), orient2d(c, d, b));
            assert!(
                !meet || (i == 0 && j == count - 1),
                "segments {i} and {j} meet"
            );
        }
    }
}

fn input(piece: &(PatternPiece, u32, bool, bool), open: f64) -> FlyInput<'_> {
    FlyInput {
        outline: &piece.0,
        edge: piece.1,
        open_mm: [0.0, open],
        top_first: piece.2,
        over_is_copy: piece.3,
    }
}

#[test]
fn the_facing_can_be_sewn_whichever_front_lies_over() {
    for lean in [0.0, 0.26, -0.26] {
        for bend in [0.0, 0.0006, -0.0006] {
            let front = Front {
                bend,
                lean,
                ..Front::default()
            };
            for given in &four(&front.piece()) {
                let input = input(given, 160.0);
                let facing = make(&input).expect("a facing");
                check(&input, &facing);
            }
        }
    }
}

/// The proof has to be able to fail: the facing of the other case, which is
/// the mirror image, lies all beside the front and not on it.
#[test]
fn the_facing_the_wrong_way_round_cannot_be_sewn() {
    let front = Front {
        bend: 0.0006,
        lean: 0.2,
        ..Front::default()
    };
    let mut fronts: Vec<PatternPiece> = vec![front.piece()];
    fronts.extend(trousers().into_iter().map(|(_, piece)| piece));
    for front in &fronts {
        for given in &four(front) {
            let right = input(given, 150.0);
            let wrong = FlyInput {
                over_is_copy: !right.over_is_copy,
                ..right
            };
            let facing = make(&wrong).expect("a facing, for the other front");
            let miss = misfit(&right, &facing);
            assert!(miss > 0.9 * FLY_WIDTH_MM, "off by {miss} mm only");
        }
    }
}

/// In the app the front drawn is that of the left of the wearer and the right
/// one lies over: the facing is then the strip of the outline itself, to the
/// bit; and its mirror image if the outline were the one over.
#[test]
fn the_two_cases_are_the_strip_and_its_mirror_image() {
    for (size, front) in trousers() {
        let [copy, itself] = [true, false].map(|over_is_copy| {
            make(&FlyInput {
                outline: &front,
                edge: 0,
                open_mm: [0.0, 150.0],
                top_first: true,
                over_is_copy,
            })
            .unwrap_or_else(|why| panic!("{size}: {why:?}"))
        });
        let inner = copy.edge_points(0);
        for p in &inner[..inner.len() - 1] {
            assert!(front.edge_points(0).contains(p), "{size}: {p} was moved");
        }
        let axis = front.points[0].x;
        assert_eq!(copy.points.len(), itself.points.len());
        // The image runs the other way: from the end of the opening.
        let k = copy.edges[0].line.end as usize - 1;
        let ring = copy.points.len() - 1;
        for (j, q) in itself.points.iter().enumerate() {
            let p = copy.points[(k + ring - j % ring) % ring];
            assert!(DVec2::new(2.0 * axis - p.x, p.y).distance(*q) < 1e-9);
        }
    }
}

#[test]
fn the_reference_trousers_take_a_fly_at_every_size() {
    for (size, front) in trousers() {
        for given in &four(&front) {
            let run = straight_run_mm(&given.0, given.1, given.2, FLY_BENT_MM);
            for open in [100.0, 130.0, 160.0, 180.0, 200.0] {
                let input = input(given, open);
                match make(&input) {
                    Ok(facing) => {
                        assert!(open <= run + 1e-6, "{size}: {open} mm of {run}");
                        check(&input, &facing);
                    }
                    Err(why) => {
                        assert!(open > run, "{size}: {open} mm of {run}: {why:?}");
                        assert_eq!(why, FlyError::Curved);
                    }
                }
            }
        }
    }
}

/// The numbers of the plan (`docs/plans/M8-patta.md`, «Stato di T2»):
/// `cargo test -p mou-pattern --test fly_props -- --ignored --nocapture`.
#[test]
#[ignore = "prints, asserts nothing"]
fn how_straight_the_centre_of_the_trousers_is() {
    for (size, front) in trousers() {
        let line = front.edge_points(0);
        let bulge = |open: f64| {
            let to = point_at(line, open);
            let along = (to - line[0]).normalize();
            let mut run = 0.0;
            let mut worst = 0.0_f64;
            for w in line.windows(2) {
                run += w[0].distance(w[1]);
                if run < open {
                    worst = worst.max(along.perp_dot(w[1] - line[0]).abs());
                }
            }
            worst
        };
        let to = point_at(line, 160.0) - line[0];
        let run = |tol| straight_run_mm(&front, 0, true, tol);
        println!(
            "| {size} | {:.1} | {:.0} | {:.0} | {:.0} | {:.0} | {:.2} | {:.2} | {:.2} |",
            to.x.atan2(to.y).to_degrees(),
            length(line),
            run(1.0),
            run(2.0),
            run(FLY_BENT_MM),
            bulge(100.0),
            bulge(160.0),
            bulge(200.0),
        );
    }
}

/// The opening `open_mm` of edge 0 of `outline`, which runs down; its copy lies
/// over.
fn of(outline: &PatternPiece, open_mm: [f64; 2]) -> FlyInput<'_> {
    FlyInput {
        outline,
        edge: 0,
        open_mm,
        top_first: true,
        over_is_copy: true,
    }
}

#[test]
fn no_facing_where_it_would_be_wrong() {
    let front = Front::default().piece();
    // Not from the waist, no length, numbers that are none.
    for open in [
        [20.0, 180.0],
        [0.0, 0.0],
        [0.0, -5.0],
        [0.0, f64::NAN],
        [f64::NAN, 160.0],
        [0.0, f64::INFINITY],
    ] {
        assert_eq!(make(&of(&front, open)), Err(FlyError::Shape), "{open:?}");
    }
    // The facing goes farther down than the opening.
    let len = front.edges[0].len_mm;
    let short = Front {
        straight: 90.0,
        ..Front::default()
    }
    .piece();
    let end = short.edges[0].len_mm;
    assert_eq!(
        make(&of(&short, [0.0, end - FLY_BELOW_MM + 1.0])),
        Err(FlyError::Short)
    );
    assert_eq!(make(&of(&front, [0.0, len + 1.0])), Err(FlyError::Short));
    // Into the curve under the body.
    assert_eq!(make(&of(&front, [0.0, 270.0])), Err(FlyError::Curved));
    // No such edge, no piece at all.
    let mut none = of(&front, [0.0, 160.0]);
    none.edge = 9;
    assert_eq!(make(&none), Err(FlyError::Shape));
    let empty = PatternPiece::new();
    assert_eq!(make(&of(&empty, [0.0, 160.0])), Err(FlyError::Shape));
    let mut stitch = vec![DVec2::ZERO];
    fly_stitch(&of(&empty, [0.0, 160.0]), &mut stitch);
    assert_eq!(stitch, [DVec2::ZERO; 0]);
    // A refusal leaves nothing behind.
    let mut out = front.clone();
    let done = fly_facing(
        &of(&front, [0.0, 270.0]),
        &mut FlyWorkspace::new(),
        &mut out,
    );
    assert!(done.is_err() && out.is_empty());

    // A dart that opens in the strip; one beside it is none of its business.
    for (at, right) in [(20.0, false), (120.0, true)] {
        let mut edges: Vec<(bool, Vec<DVec2>)> = (0..4)
            .map(|k| (false, front.edge_points(k).to_vec()))
            .collect();
        let waist = front.edge_points(4);
        let (side, centre) = (waist[0], waist[waist.len() - 1]);
        let (a, b) = (DVec2::new(at + 10.0, 0.0), DVec2::new(at, 0.0));
        let tip = DVec2::new(at + 5.0, 90.0);
        edges.push((false, vec![side, a]));
        edges.push((true, vec![a, tip]));
        edges.push((true, vec![tip, b]));
        edges.push((false, vec![b, centre]));
        let darted = piece(&edges);
        let made = make(&of(&darted, [0.0, 160.0]));
        assert_eq!(made.is_ok(), right, "a dart at {at}: {:?}", made.err());
    }
    // A front narrower than the facing, and one with a cut that comes into the
    // strip from the side.
    let bar = |notch: &[DVec2]| {
        let (a, b, c) = (
            DVec2::new(0.0, 400.0),
            DVec2::new(100.0, 400.0),
            DVec2::new(100.0, 0.0),
        );
        let centre = (0..=40).map(|k| DVec2::new(0.0, 10.0 * f64::from(k)));
        let mut side = vec![b];
        side.extend_from_slice(notch);
        side.push(c);
        piece(&[
            (false, centre.collect()),
            (false, vec![a, b]),
            (false, side),
            (false, vec![c, DVec2::ZERO]),
        ])
    };
    let cut = |x: f64| [(100.0, 90.0), (x, 85.0), (100.0, 80.0)].map(DVec2::from);
    assert!(make(&of(&bar(&[]), [0.0, 160.0])).is_ok());
    assert!(make(&of(&bar(&cut(45.0)), [0.0, 160.0])).is_ok());
    assert_eq!(
        make(&of(&bar(&cut(35.0)), [0.0, 160.0])),
        Err(FlyError::Shape)
    );
    let mut narrow = bar(&[]);
    for p in &mut narrow.points {
        p.x *= 0.35;
    }
    assert_eq!(make(&of(&narrow, [0.0, 160.0])), Err(FlyError::Shape));
}

#[test]
fn the_shield_is_a_rectangle_folded_in_two() {
    let mut out = Front::default().piece();
    for open in [100.0, 160.0, 200.0] {
        let fold = fly_shield(open, &mut out);
        simple(&out);
        let size = out.size();
        assert_eq!(
            size,
            DVec2::new(2.0 * FLY_SHIELD_MM, open + FLY_SHIELD_BELOW_MM)
        );
        assert_eq!(out.edges.len(), 4);
        assert!((out.edges[0].len_mm - size.y).abs() < 1e-12);
        assert!((out.edges[1].len_mm - size.x).abs() < 1e-12);
        // The fold divides it in two equal parts, from the waist down.
        assert_eq!(fold[0], DVec2::new(FLY_SHIELD_MM, 0.0));
        assert_eq!(fold[1], DVec2::new(FLY_SHIELD_MM, size.y));
        assert_eq!(out.edge_points(3), [DVec2::new(size.x, 0.0), DVec2::ZERO]);
        // It covers the facing, and hangs lower.
        const { assert!(FLY_SHIELD_BELOW_MM > FLY_BELOW_MM && FLY_SHIELD_MM >= FLY_WIDTH_MM) };
        assert!(off(&out.points, out.label_at) >= out.label_room_mm);
        assert!(out.grain[0].y > out.grain[1].y);
    }
    for open in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(fly_shield(open, &mut out), [DVec2::ZERO; 2]);
        assert!(out.is_empty());
    }
}

#[test]
fn how_far_an_edge_is_straight() {
    // Straight all along: the whole edge, whatever the tolerance.
    let down = |xs: &[f64]| {
        let mut line: Vec<DVec2> = (0..)
            .zip(xs)
            .map(|(k, &x)| DVec2::new(x, 50.0 * f64::from(k)))
            .collect();
        let end = line[line.len() - 1];
        let far = DVec2::new(400.0, end.y);
        line.dedup();
        let top = line[0];
        piece(&[(false, line), (false, vec![end, far, top])])
    };
    let bar = down(&[0.0; 5]);
    assert!((straight_run_mm(&bar, 0, true, 0.0) - 200.0).abs() < 1e-12);
    assert!((straight_run_mm(&bar, 0, false, 0.0) - 200.0).abs() < 1e-12);

    // An arc of radius r, sagitta 3 mm: a chord of 2 sqrt(2 r h - h h), an
    // arc of 2 r acos(1 - h / r).
    let r = 900.0_f64;
    let arc: Vec<DVec2> = (0..=400)
        .map(|k| {
            let a = f64::from(k) / r;
            DVec2::new(r * (1.0 - a.cos()), r * a.sin())
        })
        .collect();
    let (top, end) = (arc[0], arc[arc.len() - 1]);
    let bent = piece(&[
        (false, arc),
        (false, vec![end, DVec2::new(600.0, end.y), top]),
    ]);
    let expected = 2.0 * r * (1.0 - 3.0 / r).acos();
    let run = straight_run_mm(&bent, 0, true, 3.0);
    assert!((run - expected).abs() < 1.0, "{run} mm for {expected}");
    let back = straight_run_mm(&bent, 0, false, 3.0);
    assert!((back - expected).abs() < 1.0, "{back} mm for {expected}");

    // Nothing to measure.
    assert!(straight_run_mm(&bar, 7, true, 3.0).abs() < 1e-12);
    assert!(straight_run_mm(&bar, 0, true, f64::NAN).abs() < 1e-12);
    assert!(straight_run_mm(&PatternPiece::new(), 0, true, 3.0).abs() < 1e-12);
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let all = trousers();
    let (small, large) = (&all[0].1, &all[8].1);
    let of = |outline, open, over_is_copy| FlyInput {
        outline,
        edge: 0,
        open_mm: [0.0, open],
        top_first: true,
        over_is_copy,
    };
    let fresh = make(&of(small, 140.0, true)).expect("a facing");
    let (mut ws, mut out) = (FlyWorkspace::new(), PatternPiece::new());
    fly_facing(&of(large, 160.0, false), &mut ws, &mut out).expect("another facing");
    fly_facing(&of(small, 140.0, true), &mut ws, &mut out).expect("a facing");
    assert_eq!(out, fresh);
    for (a, b) in out.points.iter().zip(&fresh.points) {
        assert_eq!(a.x.to_bits(), b.x.to_bits());
        assert_eq!(a.y.to_bits(), b.y.to_bits());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// On every front the plan allows there is a facing, and it is right.
    #[test]
    fn a_nearly_straight_centre_always_takes_a_fly_that_is_right(
        open in 100.0_f64..=200.0,
        beyond in 20.0_f64..80.0,
        bulge in -2.9_f64..=2.9,
        step in 3.0_f64..25.0,
        rise in -0.3_f64..0.3,
        lean in -0.35_f64..0.35,
        case in 0_usize..4,
    ) {
        // The sagitta of an arc of curvature k over a length l is k l l / 8.
        let front = Front {
            straight: open + beyond,
            bend: 8.0 * bulge / (open * open),
            step,
            rise,
            lean,
        }
        .piece();
        let given = &four(&front)[case];
        let input = input(given, open);
        let facing = make(&input);
        prop_assert!(facing.is_ok(), "{:?}", facing.err());
        check(&input, &facing.expect("a facing"));
        let run = straight_run_mm(&given.0, given.1, given.2, FLY_BENT_MM);
        prop_assert!(run >= open, "{run} mm of {open}");
    }

    /// What is measured as straight is what the facing accepts.
    #[test]
    fn the_straight_run_is_where_the_facing_stops(
        bulge in 3.5_f64..12.0,
        turned in any::<bool>(),
        step in 3.0_f64..25.0,
        case in 0_usize..4,
    ) {
        let bulge = if turned { -bulge } else { bulge };
        let front = Front {
            straight: 260.0,
            bend: 8.0 * bulge / (200.0 * 200.0),
            step,
            ..Front::default()
        }
        .piece();
        let given = &four(&front)[case];
        let run = straight_run_mm(&given.0, given.1, given.2, FLY_BENT_MM);
        prop_assert!(run < 200.0);
        let at = make(&input(given, run));
        prop_assert!(at.is_ok(), "{run}: {:?}", at.err());
        prop_assert_eq!(make(&input(given, run + 0.5)), Err(FlyError::Curved));
    }
}
