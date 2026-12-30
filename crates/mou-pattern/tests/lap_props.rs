//! The lap of a buttoned centre ([`lap`], [`front_facing`], [`buttons`]) on
//! fronts made by hand: what the plan asks of it
//! (`docs/plans/M8-bottoni.md`, T2).

mod lap_common;

use glam::DVec2;
use lap_common::{Front, Neck};
use mou_math::orient2d;
use mou_pattern::allowance::CutLine;
use mou_pattern::lap::{
    BUTTON_GAP_MIN_MM, BUTTON_HEM_MM, BUTTON_SEAM_CLEAR_MM, BUTTON_SEAM_END_MM, BUTTON_TOP_MM,
    ButtonSpec, FacingJoin, LAP_FACING_IN_MM, LAP_LENGTH_TOL_MM, LAP_MARGIN_MM, Lap, LapError,
    LapInput, LapWorkspace, button_step_max_mm, buttons, front_facing, lap, lap_mm,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::RimKind;
use proptest::prelude::*;

/// The centre line of a front: a point of it, along it, into the piece.
struct Mid {
    from: DVec2,
    inward: DVec2,
}

impl Mid {
    fn of(piece: &PatternPiece) -> Self {
        let line = piece.edge_points(0);
        let along = (line[line.len() - 1] - line[0]).normalize();
        Self {
            from: line[0],
            inward: DVec2::new(along.y, -along.x),
        }
    }

    fn depth(&self, p: DVec2) -> f64 {
        (p - self.from).dot(self.inward)
    }

    fn mirror(&self, p: DVec2) -> DVec2 {
        p - self.inward * (2.0 * self.depth(p))
    }
}

fn off(line: &[DVec2], p: DVec2) -> f64 {
    line.windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            let part = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            (w[0] + d * part).distance(p)
        })
        .fold(f64::INFINITY, f64::min)
}

fn area(closed: &[DVec2]) -> f64 {
    0.5 * closed.windows(2).map(|w| w[0].perp_dot(w[1])).sum::<f64>()
}

/// The area of what the closed polygon has within `reach` of the centre:
/// the polygon clipped by a half plane (Sutherland and Hodgman 1974), whose
/// shoelace sum is right even where the clipped polygon runs back along
/// the line.
fn area_within(closed: &[DVec2], mid: &Mid, reach: f64) -> f64 {
    let mut kept = Vec::new();
    for w in closed.windows(2) {
        let (da, db) = (mid.depth(w[0]) - reach, mid.depth(w[1]) - reach);
        if da <= 0.0 {
            kept.push(w[0]);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            kept.push(w[0] + (w[1] - w[0]) * (da / (da - db)));
        }
    }
    let Some(&first) = kept.first() else {
        return 0.0;
    };
    kept.push(first);
    area(&kept)
}

/// Whether the closed polygon is simple and the right way round, decided
/// exactly, every segment against every other.
fn simple(closed: &[DVec2]) -> bool {
    let ring = &closed[..closed.len() - 1];
    let count = ring.len();
    let apart = |x: f64, y: f64| (x > 0.0 && y > 0.0) || (x < 0.0 && y < 0.0);
    let meet = |a: DVec2, b: DVec2, c: DVec2, d: DVec2| {
        a.max(b).cmpge(c.min(d)).all()
            && c.max(d).cmpge(a.min(b)).all()
            && !apart(orient2d(a, b, c), orient2d(a, b, d))
            && !apart(orient2d(c, d, a), orient2d(c, d, b))
    };
    for i in 0..count {
        let next = (i + 1) % count;
        if ring[i] == ring[next] {
            return false;
        }
        for j in i + 2..count {
            let last = i == 0 && j == count - 1;
            if !last && meet(ring[i], ring[next], ring[j], ring[(j + 1) % count]) {
                return false;
            }
        }
    }
    area(closed) < 0.0
}

fn inside_or_on(closed: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for w in closed.windows(2) {
        if (w[0].y > p.y) != (w[1].y > p.y) {
            let x = w[0].x + (w[1].x - w[0].x) * (p.y - w[0].y) / (w[1].y - w[0].y);
            inside ^= x > p.x;
        }
    }
    inside || off(closed, p) < 1e-6
}

fn made(piece: &PatternPiece, cut: &CutLine, e: f64) -> Result<(Lap, PatternPiece), LapError> {
    let input = LapInput {
        outline: piece,
        cut,
        edge: 0,
        lap_mm: e,
    };
    let (mut ws, mut out, mut facing) = (LapWorkspace::new(), Lap::new(), PatternPiece::new());
    lap(&input, &mut ws, &mut out)?;
    front_facing(&input, &out, &[], &mut ws, &mut facing)?;
    Ok((out, facing))
}

/// Everything the plan asks of a lap and of the facing of the front.
fn check(piece: &PatternPiece, cut: &CutLine, e: f64, out: &Lap, facing: &PatternPiece) {
    let mid = Mid::of(piece);
    let centre = piece.edge_points(0);
    let [turn, from, to] = out.turns.map(|k| k as usize);

    // The strip: the centre edge against the outline, bit for bit, and the
    // rest is the piece again once mirrored back.
    assert_eq!(out.strip.first(), out.strip.last());
    for (k, p) in out.strip[..=turn].iter().enumerate() {
        assert_eq!(*p, centre[centre.len() - 1 - k]);
    }
    assert_eq!(to, from + 1);
    assert_eq!(out.edge, [out.strip[from], out.strip[to]]);
    for (k, p) in out.strip.iter().enumerate() {
        assert!(mid.depth(*p) <= 1e-9 && mid.depth(*p) >= -e - 1e-9);
        if k != from && k != to {
            assert!(
                off(&piece.points, mid.mirror(*p)) < 1e-9,
                "point {k} of the strip"
            );
        }
    }
    for p in out.edge {
        assert!((mid.depth(p) + e).abs() < 1e-9);
        assert!(off(&piece.points, mid.mirror(p)) < 1e-9);
    }
    assert!(simple(&out.strip));
    let within = area_within(&piece.points, &mid, e);
    assert!((area(&out.strip) - within).abs() < 0.01);

    // The cutting line: simple, the old one and the image of its band.
    let wide = e + LAP_MARGIN_MM;
    assert_eq!(out.cut.points.first(), out.cut.points.last());
    assert!(simple(&out.cut.points), "the cutting line is not simple");
    // The old line may go a little beyond the centre where a margin ends
    // square: that is under the image, and counts once.
    let across = area_within(&cut.points, &mid, 0.0);
    let whole = area(&cut.points) + area_within(&cut.points, &mid, wide) - 2.0 * across;
    // A cutting line is on a grid of 8 millionths of a mm, so its stretch
    // on the centre is that far from it: 0.01 mm² along a long centre.
    // Where an edge leaves the centre at less than a right angle the notch
    // between its margin and the image is closed: more paper, never less,
    // and at most the square of the widest margin.
    let more = area(&out.cut.points).abs() - whole.abs();
    assert!((-0.05..=900.0).contains(&more), "{more} mm² more");
    let ring = &out.cut.points[..out.cut.points.len() - 1];
    for (k, p) in ring.iter().enumerate() {
        let (before, after) = (
            ring[(k + ring.len() - 1) % ring.len()],
            ring[(k + 1) % ring.len()],
        );
        let notch = orient2d(before, *p, after) > 0.0;
        // A valley away from the seam line is that of a neckline that
        // comes down to the centre; one at an end of the centre edge would
        // leave no margin there.
        let corner = [centre[0], centre[centre.len() - 1]]
            .iter()
            .any(|end| end.distance(*p) < 1e-4);
        assert!(!(notch && corner), "a notch down to the seam line at {p}");
    }
    let first = out.cut.points[0];
    for p in &out.cut.points {
        assert!(p.cmpge(out.cut.bbox[0]).all() && p.cmple(out.cut.bbox[1]).all());
        assert!(first.x <= p.x);
        let depth = mid.depth(*p);
        assert!(depth >= -wide - 1e-9);
        // It is the old line, or beyond the centre its image.
        // A point of the old line on the centre is a few millionths of a
        // mm from it, on either side.
        let _ = depth;
        assert!(off(&cut.points, *p).min(off(&cut.points, mid.mirror(*p))) < 1e-9);
    }
    // Nothing of the old line is outside the new one.
    for p in &cut.points {
        assert!(
            inside_or_on(&out.cut.points, *p),
            "{p} of the old line is cut away"
        );
    }
    assert_eq!(out.cut.bbox[0].x.to_bits(), first.x.to_bits());
    assert_eq!(out.cut.grain, cut.grain);
    // The strip is inside the cutting line: its border has its margin.
    let reach = out
        .cut
        .points
        .iter()
        .map(|p| -mid.depth(*p))
        .fold(0.0, f64::max);
    assert!((reach - wide).abs() < 1e-9);

    // The facing: its border is the border of the lap, its inner edge is
    // 45 mm inside the piece, and it is the strip and that much of the piece.
    assert_eq!(facing.edges.len(), 4);
    assert_eq!(facing.points.first(), facing.points.last());
    assert_eq!(facing.edge_points(0), &out.edge[..]);
    let border = out.edge[0].distance(out.edge[1]);
    assert!((facing.edges[0].len_mm - border).abs() <= LAP_LENGTH_TOL_MM);
    for p in facing.edge_points(2) {
        assert!((mid.depth(*p) - LAP_FACING_IN_MM).abs() < 1e-9);
    }
    assert!(simple(&facing.points), "the facing is not simple");
    let both = within + area_within(&piece.points, &mid, LAP_FACING_IN_MM);
    assert!((area(&facing.points) - both).abs() < 0.01);
    for p in &facing.points {
        let depth = mid.depth(*p);
        let old = if depth >= 0.0 { *p } else { mid.mirror(*p) };
        assert!(off(&piece.points, old) < 1e-9 || (depth - LAP_FACING_IN_MM).abs() < 1e-9);
        assert!(p.cmpge(facing.bbox[0]).all() && p.cmple(facing.bbox[1]).all());
    }
    assert!(facing.label_room_mm > 5.0);
    assert!(off(&facing.points, facing.label_at) >= facing.label_room_mm - 1e-9);
    let [lower, upper] = facing.grain;
    assert!(lower.x.to_bits() == upper.x.to_bits() && lower.y > upper.y);
}

fn front(shape: Neck, turn: f64) -> Front {
    Front {
        width: 220.0,
        height: 520.0,
        neck: [80.0, 90.0],
        shape,
        drop: 0.0,
        turn,
    }
}

#[test]
fn a_lap_on_every_neckline_whichever_way_the_centre_runs() {
    for shape in [Neck::Round, Neck::Vee, Neck::Square] {
        for turn in [0.0, 0.4, 1.5, 3.1, -2.0] {
            for (drop, hem) in [(0.0, 10.0), (40.0, 20.0), (-15.0, 10.0)] {
                for button in [10.0, 15.0, 22.0] {
                    let piece = Front {
                        drop,
                        ..front(shape, turn)
                    }
                    .piece();
                    assert!(piece.signed_area() < 0.0);
                    let cut = Front::cut(&piece, hem);
                    let e = lap_mm(button);
                    let (out, facing) = made(&piece, &cut, e).unwrap_or_else(|why| {
                        panic!("{why:?}: {shape:?}, turn {turn}, drop {drop}, button {button}")
                    });
                    check(&piece, &cut, e, &out, &facing);
                }
            }
        }
    }
}

#[test]
fn a_hem_that_rises_from_the_centre_leaves_no_notch() {
    // The margin of the hem ends square, short of the centre line: the old
    // line and its image alone would meet at the corner of the seam line.
    let piece = Front {
        drop: -40.0,
        ..front(Neck::Round, 0.2)
    }
    .piece();
    let cut = Front::cut(&piece, 20.0);
    let (out, facing) = made(&piece, &cut, 15.0).expect("a lap");
    check(&piece, &cut, 15.0, &out, &facing);
    let mid = Mid::of(&piece);
    let parts = area(&cut.points) + area_within(&cut.points, &mid, 15.0 + LAP_MARGIN_MM)
        - 2.0 * area_within(&cut.points, &mid, 0.0);
    let more = area(&out.cut.points).abs() - parts.abs();
    assert!(more > 10.0, "{more} mm² more: the notch is still there");
    let corner = piece.edge_points(0)[2];
    assert!(
        off(&out.cut.points, corner) > 1.0,
        "no margin at the corner"
    );
}

/// What the closed polygon has farther than `reach` from the centre.
fn area_beyond(closed: &[DVec2], mid: &Mid, reach: f64) -> f64 {
    area(closed) - area_within(closed, mid, reach)
}

#[test]
fn the_facing_of_the_neckline_and_of_the_hem_are_glued_to_that_of_the_front() {
    for turn in [0.0, 0.5, 2.4, -1.9] {
        for (glue_top, glue_bottom) in [(true, false), (false, true), (true, true)] {
            check_glued(
                &front(Neck::Square, turn),
                [glue_top, glue_bottom],
                [50.0, 40.0],
            );
        }
    }
}

/// The facing of the front of `front`, which has a square neckline and a
/// level hem, with the facing of the neckline (`glue[0]`) and that of the
/// hem (`glue[1]`) glued to it, each `wide` mm: everything the plan asks.
fn check_glued(front: &Front, [glue_top, glue_bottom]: [bool; 2], wide: [f64; 2]) {
    let turn = front.turn;
    {
        {
            let piece = front.piece();
            let cut = Front::cut(&piece, 10.0);
            let (neck, hem) = (front.neck_facing(wide[0]), front.hem_facing(wide[1]));
            let input = LapInput {
                outline: &piece,
                cut: &cut,
                edge: 0,
                lap_mm: 15.0,
            };
            let mut joins = Vec::new();
            if glue_bottom {
                joins.push(FacingJoin {
                    part: &hem,
                    top: false,
                });
            }
            if glue_top {
                joins.push(FacingJoin {
                    part: &neck,
                    top: true,
                });
            }
            let (mut ws, mut out) = (LapWorkspace::new(), Lap::new());
            let (mut alone, mut glued) = (PatternPiece::new(), PatternPiece::new());
            lap(&input, &mut ws, &mut out).expect("a lap");
            front_facing(&input, &out, &[], &mut ws, &mut alone).expect("a facing");
            front_facing(&input, &out, &joins, &mut ws, &mut glued).expect("a facing glued");

            // One simple piece: the facing of the front and what the others
            // have beyond its inner line.
            let mid = Mid::of(&piece);
            assert!(simple(&glued.points), "not simple at turn {turn}");
            let mut whole = area(&alone.points);
            if glue_top {
                whole += area_beyond(&neck.points, &mid, LAP_FACING_IN_MM);
            }
            if glue_bottom {
                whole += area_beyond(&hem.points, &mid, LAP_FACING_IN_MM);
            }
            assert!((area(&glued.points) - whole).abs() < 0.01);
            let count = 4 + joins.len();
            assert_eq!(glued.edges.len(), count);
            for (k, e) in glued.edges.iter().enumerate() {
                let next = &glued.edges[(k + 1) % count];
                let last = glued.points[e.line.end as usize - 1];
                assert_eq!(
                    last,
                    glued.points[next.line.start as usize % (glued.points.len() - 1)]
                );
            }

            // The border is that of the lap; the far ends are those of the
            // facings glued, bit for bit: the shoulder still meets the back.
            assert_eq!(glued.edge_points(0), &out.edge[..]);
            if glue_top {
                assert_eq!(glued.edge_points(count - 2), neck.edge_points(3));
                // Sewn without a break: the neckline from the shoulder,
                // through the centre, to the border of the lap.
                let sewn = glued.edge_points(count - 1);
                assert_eq!(sewn[0], neck.edge_points(0)[0]);
                assert_eq!(sewn[sewn.len() - 1], out.edge[0]);
                let neckline = piece.edge_points(4);
                for p in sewn {
                    let on = off(neckline, *p).min(off(neckline, mid.mirror(*p)));
                    assert!(on < 1e-9, "{p} of the sewn edge is off the neckline");
                }
            }
            if glue_bottom {
                assert_eq!(glued.edge_points(2), hem.edge_points(1));
                let sewn = glued.edge_points(1);
                assert_eq!(sewn[0], out.edge[1]);
                let hemline = piece.edge_points(1);
                for p in sewn {
                    let on = off(hemline, *p).min(off(hemline, mid.mirror(*p)));
                    assert!(on < 1e-9, "{p} of the sewn edge is off the hem");
                }
            }
            assert!(off(&glued.points, glued.label_at) >= glued.label_room_mm - 1e-9);
        }
    }
}

#[test]
fn the_lap_is_as_wide_as_the_button_and_never_under_15_mm() {
    assert_eq!(lap_mm(10.0).to_bits(), 15.0_f64.to_bits());
    assert_eq!(lap_mm(15.0).to_bits(), 15.0_f64.to_bits());
    assert_eq!(lap_mm(22.0).to_bits(), 22.0_f64.to_bits());
}

/// With a dart near the centre the facing stops before it; too near for a buttonhole, no lap.
#[test]
fn the_facing_stops_before_a_dart() {
    for (at, wide) in [
        (60.0, Some(LAP_FACING_IN_MM)),
        (48.0, Some(LAP_FACING_IN_MM)),
        (40.0, Some(37.0)),
        (26.0 + 1e-6, Some(23.0)),
        (25.9, None),
        (20.0, None),
    ] {
        let mut piece = Front {
            width: at,
            neck: [10.0, 30.0],
            ..front(Neck::Vee, 0.3)
        }
        .piece();
        let mid = Mid::of(&piece);
        // The side is the leg of a dart.
        let side = (0..piece.edges.len()).find(|&k| {
            let mut points = piece.edge_points(k).iter();
            points.all(|p| (mid.depth(*p) - at).abs() < 1e-9)
        });
        piece.edges[side.expect("a side")].kind = RimKind::Dart;
        let cut = Front::cut(&piece, 10.0);
        let made = made(&piece, &cut, 15.0);
        let Some(wide) = wide else {
            assert_eq!(made.err(), Some(LapError::Shape), "{at}");
            continue;
        };
        let (out, facing) = made.expect("a facing");
        assert!((out.facing_in_mm - wide).abs() < 1e-5, "{at}");
        assert!(simple(&facing.points));
        for p in facing.edge_points(2) {
            assert!((mid.depth(*p) - wide).abs() < 1e-5);
        }
        let whole = area_within(&piece.points, &mid, 15.0) + area_within(&piece.points, &mid, wide);
        assert!((area(&facing.points) - whole).abs() < 0.01);
    }
}

#[test]
fn no_lap_where_it_would_be_wrong() {
    let whole = front(Neck::Round, 0.3).piece();
    let cut = Front::cut(&whole, 10.0);
    // A centre that is not straight.
    let mut bent = whole.clone();
    bent.points[1].x += 0.01;
    assert_eq!(made(&bent, &cut, 15.0).err(), Some(LapError::Bent));
    // A dart within the lap and its margin.
    let mut darted = whole.clone();
    darted.edges[1].kind = RimKind::Dart;
    assert_eq!(made(&darted, &cut, 15.0).err(), Some(LapError::Shape));
    // A cutting line with a margin on the centre: what is beyond the centre
    // is under the lap.
    let mut wide = cut.clone();
    let mid = Mid::of(&whole);
    for p in &mut wide.points {
        if mid.depth(*p) < 1.0 {
            *p -= mid.inward * 10.0;
        }
    }
    let (over, _) = made(&whole, &wide, 15.0).expect("a lap all the same");
    assert!(simple(&over.cut.points));
    for p in &wide.points {
        assert!(
            inside_or_on(&over.cut.points, *p),
            "{p} of the old line is cut away"
        );
    }
    // A piece narrower than its lap, and one narrower than its facing.
    let narrow = Front {
        width: 20.0,
        neck: [10.0, 30.0],
        ..front(Neck::Vee, 0.0)
    }
    .piece();
    let narrow_cut = Front::cut(&narrow, 10.0);
    assert_eq!(
        made(&narrow, &narrow_cut, 22.0).err(),
        Some(LapError::Shape)
    );
    // An edge that is not there, a lap of no width, a lap as wide as the
    // facing.
    let input = |edge, lap_mm| LapInput {
        outline: &whole,
        cut: &cut,
        edge,
        lap_mm,
    };
    let (mut ws, mut out, mut facing) = (LapWorkspace::new(), Lap::new(), PatternPiece::new());
    assert_eq!(
        lap(&input(9, 15.0), &mut ws, &mut out),
        Err(LapError::Shape)
    );
    assert_eq!(lap(&input(0, 0.0), &mut ws, &mut out), Err(LapError::Shape));
    assert_eq!(
        lap(&input(0, f64::NAN), &mut ws, &mut out),
        Err(LapError::Shape)
    );
    assert!(out.strip.is_empty() && out.cut.is_empty());
    assert_eq!(lap(&input(0, 45.0), &mut ws, &mut out), Ok(()));
    let done = front_facing(&input(0, 45.0), &out, &[], &mut ws, &mut facing);
    assert_eq!(done, Err(LapError::Shape));
    assert_eq!(lap(&input(0, 15.0), &mut ws, &mut out), Ok(()));
    // A facing to glue that is not along the border of the piece, and the
    // same one twice.
    let join = FacingJoin {
        part: &whole,
        top: true,
    };
    let done = front_facing(&input(0, 15.0), &out, &[join], &mut ws, &mut facing);
    assert_eq!(done, Err(LapError::Shape));
    let square = front(Neck::Square, 0.3);
    let (piece, part) = (square.piece(), square.neck_facing(50.0));
    let cut = Front::cut(&piece, 10.0);
    let input = LapInput {
        outline: &piece,
        cut: &cut,
        edge: 0,
        lap_mm: 15.0,
    };
    let join = FacingJoin {
        part: &part,
        top: true,
    };
    assert_eq!(lap(&input, &mut ws, &mut out), Ok(()));
    let done = front_facing(&input, &out, &[join, join], &mut ws, &mut facing);
    assert_eq!(done, Err(LapError::Shape));
    // At the wrong end.
    let wrong = FacingJoin {
        part: &part,
        top: false,
    };
    let done = front_facing(&input, &out, &[wrong], &mut ws, &mut facing);
    assert_eq!(done, Err(LapError::Shape));
    assert!(facing.is_empty(), "a refusal leaves nothing behind");
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let piece = front(Neck::Round, 0.7).piece();
    let cut = Front::cut(&piece, 20.0);
    let (fresh, fresh_facing) = made(&piece, &cut, 15.0).expect("a lap");
    let other = Front {
        drop: 30.0,
        ..front(Neck::Square, -1.0)
    }
    .piece();
    let other_cut = Front::cut(&other, 10.0);
    let (mut ws, mut out, mut facing) = (LapWorkspace::new(), Lap::new(), PatternPiece::new());
    let dirty = LapInput {
        outline: &other,
        cut: &other_cut,
        edge: 0,
        lap_mm: 22.0,
    };
    lap(&dirty, &mut ws, &mut out).expect("another lap");
    front_facing(&dirty, &out, &[], &mut ws, &mut facing).expect("another facing");
    let input = LapInput {
        outline: &piece,
        cut: &cut,
        edge: 0,
        lap_mm: 15.0,
    };
    lap(&input, &mut ws, &mut out).expect("a lap");
    front_facing(&input, &out, &[], &mut ws, &mut facing).expect("a facing");
    assert_eq!(out, fresh);
    assert_eq!(facing, fresh_facing);
}

/// The rules of the buttons on a row that was given.
fn check_buttons(chain: f64, spec: &ButtonSpec<'_>, row: &[f64]) {
    let top = 0.5 * spec.mm + BUTTON_TOP_MM;
    let bottom = chain
        - if spec.to_hem {
            BUTTON_HEM_MM
        } else {
            0.5 * spec.mm + BUTTON_SEAM_END_MM
        };
    let most = button_step_max_mm(spec.mm);
    assert!(row.len() >= 2);
    assert!(row[0] >= top - 1e-9 && row[row.len() - 1] <= bottom + 1e-9);
    for w in row.windows(2) {
        assert!(w[1] - w[0] >= spec.mm + BUTTON_GAP_MIN_MM - 1e-9, "{row:?}");
    }
    for at in row {
        for seam in spec.seams_at_mm {
            assert!(
                (at - seam).abs() >= BUTTON_SEAM_CLEAR_MM - 1e-9,
                "{row:?} at {seam}"
            );
        }
    }
    if !spec.seams_at_mm.is_empty() {
        return;
    }
    // With no seam across: the first and the last where they must be, and no
    // step longer than allowed.
    let end = row.len() - 1;
    assert!((row[0] - top).abs() < 1e-9);
    assert!((row[end] - bottom).abs() < 1e-9, "{row:?} to {bottom}");
    let even = |row: &[f64]| {
        let step = row[1] - row[0];
        assert!(step <= most + 1e-9);
        for w in row.windows(2) {
            assert!((w[1] - w[0] - step).abs() < 1e-9, "{row:?}");
        }
    };
    let gap = spec.mm + BUTTON_GAP_MIN_MM;
    let bust = spec
        .bust_at_mm
        .filter(|at| *at - top >= gap && bottom - *at >= gap);
    match bust {
        // One at the bust, and a step on each side of it.
        Some(bust) => {
            let k = row
                .iter()
                .position(|at| (at - bust).abs() < 1e-9)
                .expect("one at the bust");
            even(&row[..=k]);
            even(&row[k..]);
        }
        None => even(row),
    }
}

#[test]
fn buttons_of_a_shirt_and_of_a_bodice_to_the_waist() {
    let mut row = Vec::new();
    let shirt = ButtonSpec {
        mm: 10.0,
        bust_at_mm: Some(175.0),
        to_hem: true,
        seams_at_mm: &[],
    };
    assert_eq!(buttons(620.0, &shirt, &mut row), Ok(()));
    check_buttons(620.0, &shirt, &row);
    assert_eq!(row.len(), 7, "{row:?}");
    let bodice = ButtonSpec {
        mm: 15.0,
        bust_at_mm: None,
        to_hem: false,
        seams_at_mm: &[],
    };
    assert_eq!(buttons(380.0, &bodice, &mut row), Ok(()));
    check_buttons(380.0, &bodice, &row);
    assert!((row[row.len() - 1] - (380.0 - 22.5)).abs() < 1e-9);
    // A bodice whose hem is at the waist, with a bust: closed to the bottom.
    let cropped = ButtonSpec {
        bust_at_mm: Some(190.0),
        ..bodice
    };
    assert_eq!(buttons(380.0, &cropped, &mut row), Ok(()));
    check_buttons(380.0, &cropped, &row);
    assert!((row[row.len() - 1] - (380.0 - 22.5)).abs() < 1e-9);
    // A dress with a waist seam across the centre.
    let dress = ButtonSpec {
        mm: 15.0,
        bust_at_mm: Some(180.0),
        to_hem: true,
        seams_at_mm: &[342.0],
    };
    assert_eq!(buttons(900.0, &dress, &mut row), Ok(()));
    check_buttons(900.0, &dress, &row);
    // Too short for two; measures that are none.
    assert_eq!(buttons(120.0, &shirt, &mut row), Err(LapError::Short));
    assert_eq!(row, Vec::<f64>::new());
    assert_eq!(buttons(f64::NAN, &shirt, &mut row), Err(LapError::Shape));
    let none = ButtonSpec { mm: 0.0, ..shirt };
    assert_eq!(buttons(600.0, &none, &mut row), Err(LapError::Shape));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// On every front with a straight centre there is a lap and a facing,
    /// and they are right.
    #[test]
    fn a_front_always_takes_a_lap_that_is_right(
        shape in prop_oneof![Just(Neck::Round), Just(Neck::Vee), Just(Neck::Square)],
        turn in -3.2_f64..3.2,
        width in 150.0_f64..320.0,
        height in 300.0_f64..900.0,
        neck_w in 60.0_f64..130.0,
        neck_d in 15.0_f64..250.0,
        drop in -20.0_f64..80.0,
        hem in prop_oneof![Just(10.0), Just(20.0), Just(30.0)],
        button in 8.0_f64..=30.0,
    ) {
        let piece = Front { width, height, neck: [neck_w, neck_d], shape, drop, turn }.piece();
        let cut = Front::cut(&piece, hem);
        let e = lap_mm(button);
        let done = made(&piece, &cut, e);
        prop_assert!(done.is_ok(), "{:?}", done.err());
        let (out, facing) = done.expect("a lap");
        check(&piece, &cut, e, &out, &facing);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// On every front with a square neckline and a level hem the facings
    /// of both are glued to that of the front, and the piece is right.
    #[test]
    fn facings_are_glued_whatever_the_front(
        turn in -3.2_f64..3.2,
        width in 220.0_f64..320.0,
        height in 300.0_f64..900.0,
        neck_w in 60.0_f64..120.0,
        neck_d in 15.0_f64..150.0,
        neck_wide in 30.0_f64..60.0,
        hem_wide in 30.0_f64..60.0,
        glue_top in any::<bool>(),
        glue_bottom in any::<bool>(),
    ) {
        let front = Front {
            width,
            height,
            neck: [neck_w, neck_d],
            shape: Neck::Square,
            drop: 0.0,
            turn,
        };
        check_glued(&front, [glue_top, glue_bottom], [neck_wide, hem_wide]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// The rules of the buttons, on chains of every length.
    #[test]
    fn the_buttons_keep_their_rules(
        chain in 60.0_f64..1400.0,
        mm in 8.0_f64..=30.0,
        bust in prop::option::of(0.0_f64..500.0),
        to_hem in any::<bool>(),
        seams in prop::collection::vec(0.0_f64..1400.0, 0..3),
        crossed in any::<bool>(),
    ) {
        let seams = if crossed { seams } else { Vec::new() };
        let spec = ButtonSpec { mm, bust_at_mm: bust, to_hem, seams_at_mm: &seams };
        let mut row = vec![1.0; 3];
        match buttons(chain, &spec, &mut row) {
            Ok(()) => check_buttons(chain, &spec, &row),
            Err(why) => {
                prop_assert_eq!(why, LapError::Short);
                prop_assert!(row.is_empty());
                // Never short where two fit with room to spare.
                let top = 0.5 * mm + BUTTON_TOP_MM;
                let room = chain - BUTTON_HEM_MM - top;
                prop_assert!(room < mm + BUTTON_GAP_MIN_MM || !seams.is_empty());
            }
        }
    }
}
