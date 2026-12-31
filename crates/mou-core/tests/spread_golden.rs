//! The reference garments opened (M3-T21, D51): skirt and bodice of `tests/golden/`, the
//! halves and those traced for the mirror (`*-piega`), at the sizes 38, 44 and 54, as the
//! scene has them on the table: lengthened, with the legs of their darts and their centres.
//!
//! Every line of every piece is opened by 1.1, 1.3, 1.6, 2, 3 and 6 times. Only what holds
//! whatever the lines of the garments are exactly: an opening either gives an outline with
//! the invariants of the plan (the checks of `mou-pattern/tests/spread_common`: the opened
//! edges by the ratio, every other edge as long as it was, darts and centres not bent, the
//! fold where it was to the bit, the same slits at every ratio, nothing touching) or is
//! refused with a reason and the piece intact; the hem of every piece of the skirts opens up
//! to twice its length, on the front with nine slits in ten of those there is room for (the
//! bodices, with a dart in the way of most slits, are mostly refused); a side opened by 1.5
//! and
//! told so is sewn to its mate as before, and told 1.4 it is not. What opens and what is
//! refused is printed, not pinned. An opened hem and a gathered waist have no teeth
//! (M3-T30e): [`an_opened_edge_has_no_teeth`].
//!
//! Kept here for the reason `hem_golden.rs` is: this crate is the first that has the
//! documents, the engine and the pieces together.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[path = "../../mou-pattern/tests/allowance_common/mod.rs"]
mod allowance_common;

#[path = "../../mou-pattern/tests/spread_common/mod.rs"]
mod spread_common;

use std::fmt::Write as _;

use make_golden::{CHECK_SIZES, GOLDEN_SIZE, apply_size, golden_dir};
use mou_core::{
    Command, Engine, Mode, PatternEdgeKind, PatternPieceView, PatternView, PieceId, UiUpdate,
};
use mou_pattern::hem::prolonged_mm;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{SeamFit, SeamInput, SeamTable, seams};
use mou_pattern::spread::{
    Rigid, SLIT_STEP_MM, Spread, SpreadError, SpreadWorkspace, spread, spread_edges,
};
use spread_common::check;

/// The reference garments, by their directory under `tests/golden/`.
const GARMENTS: [&str; 4] = ["gonna", "corpetto", "gonna-piega", "corpetto-piega"];

/// The ratios every line is opened by.
const RATIOS: [f64; 6] = [1.1, 1.3, 1.6, 2.0, 3.0, 6.0];

/// The garment in `dir` at `size`, on the table, settled.
fn garment_at(dir: &str, size: u32) -> Engine {
    let path = golden_dir().join(dir).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.process();
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "{dir} {size}: the pattern never settles"
    );
    engine
}

fn table(engine: &mut Engine) -> PatternView {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    update.pattern.expect("the pattern section")
}

/// A piece on the table, as an opening reads it.
struct Part {
    id: PieceId,
    /// Lengthened: what is opened.
    piece: PatternPiece,
    centre: Vec<Option<CentreKind>>,
    legs: Vec<[u32; 2]>,
    /// Per edge: a hem, as the table says.
    hem: Vec<bool>,
}

impl Part {
    fn rigid(&self) -> Rigid<'_> {
        Rigid {
            centre: &self.centre,
            legs: &self.legs,
            rise: &[],
        }
    }
}

fn part_of(engine: &Engine, view: &PatternPieceView) -> Part {
    let pattern = &engine.scene().pattern;
    let piece = pattern.hemmed(view.id).expect("on the table").clone();
    assert_eq!(piece.edges.len(), view.edges.len());
    let centre = (view.edges.iter())
        .map(|edge| match edge.kind {
            PatternEdgeKind::Fold => Some(CentreKind::Fold),
            PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
            PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
            _ => None,
        })
        .collect();
    let slot = (pattern.seam_pieces())
        .position(|id| id == view.id)
        .expect("in the seams");
    Part {
        id: view.id,
        piece,
        centre,
        legs: pattern.seams().legs_of(slot).collect(),
        hem: view.edges.iter().map(|edge| edge.hem).collect(),
    }
}

/// The lines of `part` that an opening can open, each once, in the order of the outline.
fn lines(part: &Part) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    let mut open = Vec::new();
    for edge in &part.piece.edges {
        spread_edges(&part.piece, edge.curve, part.rigid(), &mut open);
        if open.contains(&true) && !found.contains(&edge.curve) {
            found.push(edge.curve);
        }
    }
    found
}

/// Opens `part` along `curve` at every ratio, checks what comes of it, and says what did:
/// at each ratio, what was done or why not.
fn open_line(
    what: &str,
    part: &Part,
    curve: u32,
    ws: &mut SpreadWorkspace,
) -> Vec<Result<Spread, SpreadError>> {
    let rigid = part.rigid();
    let mut same = part.piece.clone();
    assert_eq!(
        spread(&mut same, curve, 1.0, rigid, ws),
        Ok(Spread::default())
    );
    assert_eq!(same, part.piece, "{what}: a ratio of 1");
    let mut slits = None;
    RATIOS
        .iter()
        .map(|&ratio| {
            let what = format!("{what} at {ratio}");
            let mut opened = part.piece.clone();
            let result = spread(&mut opened, curve, ratio, rigid, ws);
            // The same bytes from a new workspace.
            let mut again = part.piece.clone();
            assert_eq!(
                spread(&mut again, curve, ratio, rigid, &mut SpreadWorkspace::new()),
                result,
                "{what}"
            );
            assert_eq!(again, opened, "{what}: not the same twice");
            match result {
                Ok(done) => {
                    check(&what, &part.piece, &opened, curve, ratio, rigid, done);
                    // The same slits at every ratio.
                    assert_eq!(*slits.get_or_insert(done.slits), done.slits, "{what}");
                }
                Err(error) => {
                    assert_eq!(opened, part.piece, "{what}: refused and touched");
                    assert!(
                        matches!(
                            error,
                            SpreadError::NoPivot | SpreadError::Crossing | SpreadError::Turn
                        ),
                        "{what}: {error}"
                    );
                }
            }
            result
        })
        .collect()
}

/// Ratios just above 1 (M3 review D, m1): an edge that opens by a tenth opens by a hair too.
/// The waist of the back of the circle skirt at 54 was refused with `Turn` from 1.00005 to
/// 1.00013: a point the edge is redrawn through was moved to a point of the outline a
/// thousandth of a millimetre away, and the edge between two such points was still measured
/// to where the point had been, so the two were further apart than the edge was to be long.
#[test]
fn an_edge_opens_by_a_hair() {
    const HAIRS: [f64; 6] = [1.000_05, 1.000_08, 1.000_1, 1.000_13, 1.000_2, 1.001];
    let mut ws = SpreadWorkspace::new();
    let mut bad = Vec::new();
    for dir in ["gonna-ruota", "gonna", "corpetto"] {
        for size in CHECK_SIZES {
            let mut engine = garment_at(dir, size);
            for view in &table(&mut engine).pieces {
                let part = part_of(&engine, view);
                for curve in lines(&part) {
                    let opens = |ratio: f64, ws: &mut SpreadWorkspace| {
                        spread(&mut part.piece.clone(), curve, ratio, part.rigid(), ws)
                    };
                    if opens(1.1, &mut ws).is_err() {
                        continue;
                    }
                    for ratio in HAIRS {
                        if let Err(error) = opens(ratio, &mut ws) {
                            bad.push(format!(
                                "{dir} {size} piece {} line {curve} at {ratio}: {error}",
                                part.id.0
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "edges that do not open:\n  {}",
        bad.join("\n  ")
    );
}

#[test]
fn the_reference_garments_are_opened_or_say_why_not() {
    let mut ws = SpreadWorkspace::new();
    let mut report = String::new();
    let (mut lines_tried, mut opened, mut refused) = (0, 0, 0);
    for dir in GARMENTS {
        for size in CHECK_SIZES {
            let mut engine = garment_at(dir, size);
            let view = table(&mut engine);
            assert_eq!(view.pieces.len(), 2, "{dir} {size}: front and back");
            for piece_view in &view.pieces {
                let part = part_of(&engine, piece_view);
                for curve in lines(&part) {
                    let what = format!("{dir} {size} piece {} line {curve}", part.id.0);
                    let results = open_line(&what, &part, curve, &mut ws);
                    lines_tried += 1;
                    let mut open = Vec::new();
                    spread_edges(&part.piece, curve, part.rigid(), &mut open);
                    let (mut len, mut room) = (0.0, 0);
                    for e in (0..open.len()).filter(|&e| open[e]) {
                        len += part.piece.edges[e].len_mm;
                        // The prolongation of a lengthened hem is not slit.
                        let body = part.piece.edges[e].len_mm
                            - prolonged_mm(&part.piece, e).iter().sum::<f64>();
                        room += (body / SLIT_STEP_MM).ceil() as u32;
                    }
                    let hem = (0..open.len()).any(|e| open[e] && part.hem[e]);
                    let said: Vec<String> = (results.iter())
                        .map(|result| match result {
                            Ok(done) => format!("{:.0}°", done.turn_deg),
                            Err(SpreadError::NoPivot) => "no pivot".to_owned(),
                            Err(SpreadError::Turn) => "turn".to_owned(),
                            Err(_) => "crossing".to_owned(),
                        })
                        .collect();
                    let slits = results.iter().find_map(|r| r.ok().map(|done| done.slits));
                    writeln!(
                        report,
                        "{what}{}: {len:.0} mm, slits {} of {room}: {}",
                        if hem { " (hem)" } else { "" },
                        slits.map_or("-".to_owned(), |n| n.to_string()),
                        said.join(", ")
                    )
                    .expect("a line");
                    opened += results.iter().filter(|r| r.is_ok()).count();
                    refused += results.iter().filter(|r| r.is_err()).count();
                    // A piece that has nothing to hinge on has nothing at any ratio.
                    if results.contains(&Err(SpreadError::NoPivot)) {
                        assert!(
                            results.iter().all(|r| *r == Err(SpreadError::NoPivot)),
                            "{what}: {results:?}"
                        );
                    }
                    // The skirts: the hem opens at the ratios of a flared skirt. The front
                    // has no dart and gets nearly every slit there is room for: those
                    // beside the side would run along it and out of the piece where it
                    // curves in at the waist.
                    if dir.starts_with("gonna") && hem {
                        for (ratio, result) in RATIOS.iter().zip(&results).take(4) {
                            assert!(result.is_ok(), "{what} at {ratio}: {result:?}");
                        }
                        let made = slits.expect("opened");
                        let least = if part.piece.edges.len() == 4 { 9 } else { 7 };
                        assert!(10 * made >= least * room, "{what}: {made} slits of {room}");
                    }
                }
            }
        }
    }
    println!("{report}");
    println!("{lines_tried} lines: {opened} openings, {refused} refusals");
    // Every skirt opens hem and waist on both pieces at four ratios at least: 2 skirts ×
    // 3 sizes × 2 pieces × 2 lines × 4.
    assert!(opened >= 6 * 2 * 2 * 4, "{opened} openings");
}

/// The side seam of the skirt opened on the front alone, as a sleeve head is on its
/// armhole: told the ratio, the seams find it as long as its mate when it is sewn, and
/// say from what to what it is gathered; told another ratio, they say it is off.
#[test]
#[allow(clippy::too_many_lines)]
fn a_side_opened_and_told_so_is_sewn_to_its_mate() {
    let mut engine = garment_at("gonna", GOLDEN_SIZE);
    let view = table(&mut engine);
    let parts: Vec<Part> = (view.pieces.iter())
        .map(|piece_view| part_of(&engine, piece_view))
        .collect();
    let scene = engine.scene();
    let table_before = scene.pattern.seams();
    // The seam between the two pieces, and the edge of the first on it.
    let join = (table_before.seams.iter())
        .find(|seam| seam.sides[0].piece != seam.sides[1].piece)
        .expect("a seam between front and back");
    let side = (join.sides.iter())
        .find(|side| side.piece == 0)
        .expect("a side of the first piece");
    let (edge, curve) = (
        side.edge as usize,
        parts[0].piece.edges[side.edge as usize].curve,
    );
    let mut opened = parts[0].piece.clone();
    let done = spread(
        &mut opened,
        curve,
        1.5,
        parts[0].rigid(),
        &mut SpreadWorkspace::new(),
    )
    .expect("the side opens");
    check(
        "the side of the skirt",
        &parts[0].piece,
        &opened,
        curve,
        1.5,
        parts[0].rigid(),
        done,
    );
    let mut open = Vec::new();
    spread_edges(&parts[0].piece, curve, parts[0].rigid(), &mut open);
    assert!(open[edge]);
    let seams_with = |told: f64| {
        let fullness: Vec<f64> = open.iter().map(|&o| if o { told } else { 1.0 }).collect();
        let outlines = [&opened, &parts[1].piece];
        let inputs: Vec<SeamInput<'_>> = (parts.iter().zip(outlines).enumerate())
            .map(|(k, (part, outline))| SeamInput {
                id: part.id.0,
                region: scene.pieces.region(part.id).expect("a region"),
                mesh: scene.pattern.mesh(part.id).expect("a mesh"),
                outline,
                base: scene.pattern.outline(part.id).expect("an outline"),
                centre: &part.centre,
                fullness: if k == 0 { &fullness } else { &[] },
            })
            .collect();
        let mut table = SeamTable::new();
        seams(&inputs, &mut table);
        table
    };
    let find = |table: &SeamTable| {
        *(table.seams.iter())
            .find(|seam| {
                seam.sides[0].piece != seam.sides[1].piece
                    && seam
                        .sides
                        .iter()
                        .any(|s| s.piece == 0 && s.edge == side.edge)
            })
            .expect("the seam of the side")
    };
    let told = seams_with(1.5);
    let seam = find(&told);
    assert_eq!(seam.fit(), SeamFit::Matched, "{seam:?}");
    assert!(
        (seam.diff_mm() - join.diff_mm()).abs() < 1e-6,
        "sewn, the two sides differ by what they did: {} and {}",
        seam.diff_mm(),
        join.diff_mm()
    );
    let gather = seam.gather().expect("gathered");
    assert!(
        (gather.from_mm - 1.5 * gather.to_mm).abs() < 0.5,
        "{gather:?}"
    );
    println!(
        "the side of the skirt: {:.3} mm gathered to {:.3}, sewn difference {:.4} mm",
        gather.from_mm,
        gather.to_mm,
        seam.diff_mm()
    );
    // As many notches on the two sides, at the same fractions.
    let on = |piece: usize, edge: u32| {
        let len = if piece == 0 {
            opened.edges[edge as usize].len_mm
        } else {
            parts[1].piece.edges[edge as usize].len_mm
        };
        let mut at: Vec<f64> = (told.notches_of(piece).iter())
            .filter(|notch| notch.edge == edge && notch.mate != mou_pattern::seams::NO_NOTCH)
            .map(|notch| notch.s_mm / len)
            .map(|share| share.min(1.0 - share))
            .collect();
        at.sort_by(f64::total_cmp);
        at
    };
    let other = (seam.sides.iter())
        .find(|s| s.piece != 0)
        .expect("the other side");
    let (ours, theirs) = (on(0, side.edge), on(1, other.edge));
    assert!(!ours.is_empty(), "notches on the opened side");
    assert_eq!(ours.len(), theirs.len());
    // The two sides run opposite ways: the fractions are compared from the nearer end.
    let mut pairs: Vec<(f64, f64)> = ours.iter().copied().zip(theirs.iter().copied()).collect();
    pairs.retain(|(a, b)| (a - b).abs() > 1e-6);
    assert!(pairs.is_empty(), "notches at other fractions: {pairs:?}");
    // Told another ratio, the seam is off by the difference.
    let seam = find(&seams_with(1.4));
    assert!(matches!(seam.fit(), SeamFit::Off { .. }), "{seam:?}");
}

/// What an edge looks like from close by (review of M3 stage C, m2; M3-T30e): the turns
/// from each of its segments to the next.
#[derive(Debug, Clone, Copy, Default)]
struct Rough {
    /// Its points, those closer than a thousandth of a millimetre as one.
    points: usize,
    /// The largest turn at a point, degrees.
    turn_deg: f64,
    /// Half the largest difference between the turns at two points that follow each other,
    /// degrees: what the teeth of a saw are, a turn one way and then the other. A smooth
    /// curve has turns that change little from a point to the next.
    alternating_deg: f64,
    /// Farthest a point is from the line through the middles of the two segments that meet
    /// there, mm: how far the teeth stand out of the smooth line.
    off_mm: f64,
    /// How much shorter the line through the middles of the segments is than the edge, as a
    /// share of the edge.
    line_short: f64,
}

fn rough(points: &[glam::DVec2]) -> Rough {
    use glam::DVec2;
    let mut p: Vec<DVec2> = Vec::with_capacity(points.len());
    for &point in points {
        if p.last().is_none_or(|last| last.distance(point) > 1e-3) {
            p.push(point);
        }
    }
    let turn = |a: DVec2, b: DVec2| a.perp_dot(b).atan2(a.dot(b)).to_degrees();
    let turns: Vec<f64> = p
        .windows(3)
        .map(|w| turn(w[1] - w[0], w[2] - w[1]))
        .collect();
    let off = p
        .windows(3)
        .map(|w| {
            let (a, b) = (w[0].midpoint(w[1]), w[1].midpoint(w[2]));
            (w[1] - a).perp_dot(b - a).abs() / (b - a).length()
        })
        .fold(0.0, f64::max);
    let length: f64 = p.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut line = 0.0;
    let mut at = p[0];
    for w in p.windows(2) {
        let middle = w[0].midpoint(w[1]);
        line += at.distance(middle);
        at = middle;
    }
    line += at.distance(p[p.len() - 1]);
    Rough {
        points: p.len(),
        turn_deg: turns.iter().fold(0.0, |m, t| m.max(t.abs())),
        alternating_deg: turns
            .windows(2)
            .map(|w| 0.5 * (w[0] - w[1]).abs())
            .fold(0.0, f64::max),
        off_mm: off,
        line_short: 1.0 - line / length,
    }
}

/// What the opening adds to the turns of an edge: half the largest difference, from a point
/// of the opened edge to the next, of the turn there less what is left there of the turn of
/// the edge as it was at the same share of its length, degrees. The opening gathers an edge
/// evenly, so the same share is the same place; an edge that had a corner still has it,
/// milder by the ratio, and that is not a tooth.
fn added_deg(before: &[glam::DVec2], after: &[glam::DVec2]) -> f64 {
    use glam::DVec2;
    let clean = |points: &[DVec2]| {
        let mut p: Vec<DVec2> = Vec::with_capacity(points.len());
        for &point in points {
            if p.last().is_none_or(|last| last.distance(point) > 1e-3) {
                p.push(point);
            }
        }
        p
    };
    let (was, is) = (clean(before), clean(after));
    let length = |p: &[DVec2]| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    let (was_len, is_len) = (length(&was), length(&is));
    // The edge as it was, at the shares of its length the points of the opened one are at.
    let mut same = Vec::with_capacity(is.len());
    let (mut k, mut walked, mut reached) = (0, 0.0, 0.0);
    for (i, point) in is.iter().enumerate() {
        if i > 0 {
            reached += is[i - 1].distance(*point);
        }
        let along = was_len * reached / is_len;
        while k + 2 < was.len() && walked + was[k].distance(was[k + 1]) < along {
            walked += was[k].distance(was[k + 1]);
            k += 1;
        }
        let t = ((along - walked) / was[k].distance(was[k + 1])).clamp(0.0, 1.0);
        same.push(was[k].lerp(was[k + 1], t));
    }
    let turn = |a: DVec2, b: DVec2| a.perp_dot(b).atan2(a.dot(b)).to_degrees();
    let turns = |p: &[DVec2]| -> Vec<f64> {
        p.windows(3)
            .map(|w| turn(w[1] - w[0], w[2] - w[1]))
            .collect()
    };
    // Drawn out to `is_len / was_len` times its length, a corner of the edge turns by as
    // many times less: the chord across it is longer, and no further from the corner.
    let added: Vec<f64> = (turns(&is).iter().zip(turns(&same)))
        .map(|(is, was)| is - was * was_len / is_len)
        .collect();
    added
        .windows(2)
        .map(|w| 0.5 * (w[0] - w[1]).abs())
        .fold(0.0, f64::max)
}

impl std::fmt::Display for Rough {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} points, turns up to {:.2}°, alternating by ±{:.2}°, points up to {:.3} mm off \
             the line through the middles, which is {:.3}% shorter",
            self.points,
            self.turn_deg,
            self.alternating_deg,
            self.off_mm,
            100.0 * self.line_short
        )
    }
}

/// The most the turns of an opened hem or waist of the skirts alternate by, degrees. Until
/// M3-T30e: 3.8° to 17.5°. Until M3-T30f, 2.09° on the back of the circle skirt at 54, whose
/// lengthened hem had twelve points and turned by 9.5° at one; then 1.78° on the front at 38,
/// where the level of the hem came to a point of 5.4°. With the hollows of the level rounded
/// (M3 review D, M1) the hems alternate by 0.16° to 0.98° (the back at 54, in the blend
/// beside the side), and the waists by 1.7° at the most.
const ALTERNATING_DEG: f64 = 2.0;

/// ... and the hems of the circle skirt alone by this.
const HEM_ALTERNATING_DEG: f64 = 1.25;

/// The most the opening adds to the turns of such an edge, degrees ([`added_deg`]): on the
/// hems 0.51° at the most (the front at 38), 0.05° to 0.45° on the others.
const ADDED_DEG: f64 = 0.75;

/// The numbers of m2 (review of M3 stage C) and of M3-T30e: the hem of the half circle skirt
/// as the document opens it, and the waist of the skirt gathered by 1.3 and by 2. An opened
/// edge is no saw: its turns alternate by [`ALTERNATING_DEG`] at the most, and what the
/// opening adds to them by [`ADDED_DEG`] (the hems alternate by [`HEM_ALTERNATING_DEG`]).
/// The sides of the skirt, opened below their
/// prolongation to the lengthened hem, are printed and not held to that: the prolongation is
/// not gathered, and the edge turns where it ends.
#[test]
fn an_opened_edge_has_no_teeth() {
    let mut bad = Vec::new();
    let mut said = String::new();
    let mut read =
        // `held`: the most its turns may alternate by, if it is held to that.
        |what: String, was: &PatternPiece, is: &PatternPiece, e: usize, held: Option<f64>| {
            let now = rough(is.edge_points(e));
            let added = added_deg(was.edge_points(e), is.edge_points(e));
            writeln!(
            said,
            "{what}, edge {e} of {:.1} mm: {now} | the opening adds ±{added:.2}° | as it was: {}",
            is.edges[e].len_mm,
            rough(was.edge_points(e))
        )
        .expect("a line");
            if held.is_some_and(|most| now.alternating_deg > most || added > ADDED_DEG) {
                bad.push(format!(
                    "{what}, edge {e}: turns alternating by ±{:.2}°, ±{added:.2}° of the opening",
                    now.alternating_deg
                ));
            }
        };
    for size in CHECK_SIZES {
        let mut engine = garment_at("gonna-ruota", size);
        for view in &table(&mut engine).pieces {
            let pattern = &engine.scene().pattern;
            let opened = pattern.opened(view.id).expect("an outline");
            let hemmed = pattern.hemmed(view.id).expect("an outline");
            for (e, edge) in view.edges.iter().enumerate() {
                if edge.hem {
                    let what = format!("gonna-ruota {size} piece {}: hem", view.id.0);
                    read(what, hemmed, opened, e, Some(HEM_ALTERNATING_DEG));
                }
            }
        }
        let mut engine = garment_at("gonna", size);
        let mut ws = SpreadWorkspace::new();
        for view in &table(&mut engine).pieces {
            let part = part_of(&engine, view);
            for curve in lines(&part) {
                let hem = (part.piece.edges.iter().zip(&part.hem))
                    .any(|(edge, &hem)| hem && edge.curve == curve);
                if hem {
                    continue;
                }
                for ratio in [1.3, 2.0] {
                    let mut opened = part.piece.clone();
                    if spread(&mut opened, curve, ratio, part.rigid(), &mut ws)
                        .is_ok_and(|d| !d.is_none())
                    {
                        let mut open = Vec::new();
                        spread_edges(&part.piece, curve, part.rigid(), &mut open);
                        for e in (0..open.len()).filter(|&e| open[e]) {
                            // The waist: the edges that do not arrive at the hem.
                            let waist = prolonged_mm(&part.piece, e).iter().all(|&mm| mm <= 0.0);
                            let what = format!(
                                "gonna {size} piece {}: line {curve} at {ratio}",
                                part.id.0
                            );
                            read(
                                what,
                                &part.piece,
                                &opened,
                                e,
                                waist.then_some(ALTERNATING_DEG),
                            );
                        }
                    }
                }
            }
        }
    }
    println!("{said}");
    assert!(
        bad.is_empty(),
        "opened edges with teeth:\n  {}",
        bad.join("\n  ")
    );
}
