//! How level a lengthened hem is (M3-T30c, review M3-c m3): the skirts of `tests/golden/`
//! (`gonna`, `gonna-piega`, `gonna-ruota`) at the sizes 38, 44 and 54, read at the three steps
//! of the chain, so that a hem that is not level says where it stops being so:
//!
//! 1. **the line of the hem as it is flattened** (`outline`): how far it is from the waist;
//! 2. **the hem lengthened, before any opening** (`hemmed`): how far it is from the line of
//!    the hem it was. This is what `drop_hem` promises: the drop, everywhere, but for a blend
//!    of [`BLEND_MM`] where an edge that arrives at the hem is not square to it and leans over
//!    it (plan M3-d, R5: the seams win, they are longer by exactly the drop);
//! 3. **the hem opened** (`opened`, the circle skirt alone): how far it is from the waist,
//!    against step 1 plus the drop.
//!
//! Distances are read at the points of the hem, to the nearest point of the other line, and
//! along its chords ([`CHORD_PLACES`] places on each): between two points the hem is a chord,
//! and the level of a chord is not that of its ends. Since M3-T30f the lengthened hem has the
//! points it takes for its chords to be on the level too ([`CHORD_MM`]), and it turns by
//! [`TURN_DEG`] at the most from one chord to the next, but in the blends. Where the level
//! would come to a point the hem is rounded, [`ROUND_MM`] beyond the level at the most (M3
//! review D, M1). An opened hem is redrawn through points of
//! those chords, one every 5 mm of the hem as it was (`mou_pattern::spread`, "The edge
//! afterwards"): its points have the level of the chords.
//!
//! What the review measured (hem to waist on the circle skirt as printed: front 535.3 to 540.0
//! and back 537.0 to 540.0 at 44, front 525.8 to 541.8 at 54) is step 3.
//!
//! # Where the hem stopped being level, and what is left
//!
//! At step 2, in `drop_hem`: every point of the hem moved by the drop along a direction that
//! turns evenly from one neighbour of the hem to the other, but the line of the hem does not
//! turn as they do (the side of these skirts is 10 to 18 degrees out of square with it, and
//! half way the direction was up to 22 degrees off the normal of the line). Hem to the line
//! of the hem, at the points of the hem, before and after M3-T30c:
//!
//! | | 38 front | 38 back | 44 front | 44 back | 54 front | 54 back |
//! | --- | --- | --- | --- | --- | --- | --- |
//! | `gonna` (400), before | 395.13..400 | 399.01..400 | 395.72..400 | 399.27..400 | 392.95..400 | 397.77..400 |
//! | `gonna-ruota` (500), before | 492.56..500 | 495.35..500 | 493.13..500 | 498.77..500 | 482.53..500 | 493.85..500 |
//! | both, after, outside the blends | the drop | the drop | the drop | the drop | the drop | the drop |
//! | `gonna-ruota`, after, in the blends | 499.97 | 495.35 | 499.99 | 498.77 | 499.88 | 493.85 |
//!
//! **Step 3 was open until M3-T30e, and it was not `drop_hem`**: opening a hem that is level
//! lifted it where a side is not square to it (the slits went from a fraction of the length of
//! the hem to the same fraction of the waist, and the hem has more of its length towards a
//! side that leans away). Hem to waist on the circle skirt as printed, front, at 38, 44, 54:
//!
//! | | 38 | 44 | 54 |
//! | --- | --- | --- | --- |
//! | lengthened, at its points | 539.39..541.61 | 539.34..540.00 | 538.77..541.77 |
//! | lengthened, along its chords | 539.39..541.78 | 538.00..540.56 | 537.86..541.94 |
//! | opened, until T30e | 539.39..546.30 | 539.96..544.37 | 540.79..546.07 |
//! | opened, hinged at the feet of the normals | 539.39..542.15 | 538.01..540.57 | 537.89..541.94 |
//!
//! With every slit hinged at the foot of the normal of the hem, and the part of the hem
//! beyond the waist a fan about its corner, the opened hem is where the lengthened one was,
//! chords and all, within [`SAME_MM`]: [`the_opening_leaves_a_hem_where_it_was`]. What is
//! left between that and "540 everywhere" was in the two steps before: the line of the hem is
//! not 40 mm from the waist everywhere (step 1), and the lengthened hem had few points, a
//! chord of which was up to 1.3 mm inside its level and 2.4 outside (step 2, declared with
//! M3-T30c). `crates/mou-pattern/tests/hem_props.rs` has the same on a band of paper.
//!
//! # The chords (M3-T30f)
//!
//! `drop_hem` now adds a point where a chord of the new hem leaves the level by more than
//! 0.02 mm. The lengthened hem along its chords, outside the blends, before and after:
//!
//! | | 38 front | 38 back | 44 front | 44 back | 54 front | 54 back |
//! | --- | --- | --- | --- | --- | --- | --- |
//! | `gonna` (400), before | 398.71..400.82 | 399.01..400.00 | 399.44..400.30 | 399.56..400.00 | 399.19..400.27 | 399.45..400.16 |
//! | `gonna-ruota` (500), before | 498.71..501.48 | 495.35..500.13 | 498.66..500.61 | 498.77..500.00 | 498.65..502.44 | 493.85..500.00 |
//! | all three, after | the drop − 0.02 .. + 0.07 | | | | | |
//!
//! What is left of step 3 is step 1: the circle skirt as printed is as far from the waist as
//! the line of its hem was, plus 500, within 0.2 mm on the front (539.39..541.77, 539.17..540.01
//! and 538.67..541.77 at 38, 44, 54, the line of the hem being at 39.39..41.61, 39.36..40.00
//! and 38.84..41.77).
//!
//! # The hollows (M3 review D, M1)
//!
//! Where the line of the hem is hollow towards the new hem, the line at the drop from it
//! turns in less room than the hem did, and where the hollow turns in less room than the drop
//! it comes to a point: up to 16° on the front of `gonna` from 46 up (review D: 15.95° at 50
//! by 125 mm), 14.1° on `gonna-piega`, 5.7° on the circle skirt. `drop_hem` now closes the
//! hollows of the level with a disc of 100 mm (a smaller one where that would take the hem
//! more than 1 mm beyond the level): the hem turns by [`TURN_DEG`] at the most at the nine
//! sizes and for every drop from 100 to 1000 mm, on the three skirts and on the whole circle
//! ([`a_hem_has_no_corner_at_any_size_or_drop`]), and it is beyond the drop by [`ROUND_MM`] at
//! the most, there and nowhere else.

use std::fmt::Write as _;

use glam::DVec2;
use mou_core::{Command, Edit, EditLabel, Engine, GestureId, Mode, PatternView, PieceId};
use mou_pattern::hem::prolonged_mm;
use mou_pattern::outline::PatternPiece;

/// The skirts with a lengthened hem.
const GARMENTS: [&str; 3] = ["gonna", "gonna-piega", "gonna-ruota"];
const SIZES: [u32; 3] = [38, 44, 54];

/// The new hem is at the drop from the old one to this, mm, at its points (plan M3-d, T30c):
/// they are brought there to a nanometre, and the arc that rounds a hollow leaves the level
/// to a micron.
const LEVEL_MM: f64 = 2e-3;

/// ... or beyond it by this at the most, mm, where the hem rounds a hollow of the level (M3
/// review D, M1; `HEM_ROUND_MM`).
const ROUND_MM: f64 = 1.0 + 1e-3;

/// The nine sizes, and the drops every hem is read at for its corners, mm.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const DROPS_MM: [f64; 10] = [
    100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0,
];

/// ... and to this along its chords, mm (M3-T30f): 0.02 where `drop_hem` asks a chord, 0.07
/// on the chord of 2 mm or less beside a corner of the level (the front of `gonna-piega` at
/// 54).
const CHORD_MM: f64 = 0.1;

/// The most the new hem turns from one chord to the next, degrees, outside the blends (M3
/// review D, M1: it was up to 16°).
const TURN_DEG: f64 = 3.0;

/// No segment of a lengthened hem is shorter than this, mm (M3 review, m1: the rounding
/// added the end of a hollow beside a point the hem had, 97 hems of 11,520 with a segment
/// under 0.05 mm).
const SEGMENT_MM: f64 = 0.05;

/// The whole circle of `wheel_golden.rs`: the fan of each of its pieces, degrees.
const WHOLE_FAN_DEG: f64 = 90.0;

/// The chords of the new hem are read at this many places each, their ends left out.
const CHORD_PLACES: u32 = 16;

/// The blend (plan M3-d, R5): within this much of the end of the hem, mm along the hem as it
/// was, the new hem may be short of its level, where the edge that arrives there leans over
/// the hem.
const BLEND_MM: f64 = 30.0;

/// ... or within this many times what the end is short of the level, if that is longer (the
/// back of the whole circle at 54, lengthened by 1000: 7.6 mm short, 30.4 mm).
const BLEND_RUN: f64 = 4.0;

/// Where a point of the new hem is along the old one is read here from where it is along
/// the new one, as if the hem were drawn out evenly; it is not quite, and the blend is taken
/// longer by this.
const BLEND_SLACK: f64 = 1.1;

/// The most the end of a hem is short of its level on these garments, mm: the circle skirt
/// (4.65, 1.23 and 6.15 at the side of the back at 38, 44, 54) and the other two (1.00 at
/// the side of the back at 38).
const SHORT_WHEEL_MM: f64 = 6.5;
const SHORT_SKIRT_MM: f64 = 1.1;

/// An edge that arrives at the hem is longer by the drop to this, mm.
const EXACT_MM: f64 = 1e-9;

/// The two sides of a seam differ, lengthened, by what they differed before to this, mm.
const SIDES_MM: f64 = 0.002;

/// The opened hem against the level of the hem before it is opened, mm: what the opening
/// moves it by ([`SAME_MM`]).
const OPENED_MM: f64 = SAME_MM;

/// The opened hem is as far from the waist as the lengthened one, along its chords, within
/// this, mm, least and most: on the circle skirt 0.16 at the most on the front (at 38; it was
/// 0.37 until M3-T30f) and 0.42 on the back (at 44, beside the side, whose end is short of
/// the level: the blend). Until M3-T30e the front was lifted by 4.3 to 4.7 mm.
const SAME_MM: f64 = 0.5;

/// The most the end of a hem may be short of its level on the garment `name`, mm.
fn short_of(name: &str) -> f64 {
    if name == "gonna-ruota" {
        SHORT_WHEEL_MM
    } else {
        SHORT_SKIRT_MM
    }
}

fn golden_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// The garment on the body of `size`, as its document has it, in the pattern mode and settled.
fn garment_at(name: &str, size: u32) -> Engine {
    let path = golden_dir().join(name).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "{name} {size}: the pattern never settles"
    );
    engine
}

/// Distance of `p` from the polylines `lines`.
fn distance(lines: &[Vec<DVec2>], p: DVec2) -> f64 {
    lines
        .iter()
        .flat_map(|line| line.windows(2))
        .map(|pair| {
            let along = pair[1] - pair[0];
            let t = ((p - pair[0]).dot(along) / along.length_squared().max(1e-300)).clamp(0.0, 1.0);
            (pair[0] + t * along).distance(p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Smallest and largest.
#[derive(Clone, Copy, Debug)]
struct Span {
    low: f64,
    high: f64,
}

impl Span {
    fn of(values: impl Iterator<Item = f64>) -> Self {
        values.fold(
            Self {
                low: f64::INFINITY,
                high: f64::NEG_INFINITY,
            },
            |span, v| Self {
                low: span.low.min(v),
                high: span.high.max(v),
            },
        )
    }
}

impl std::fmt::Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}..{:.2}", self.low, self.high)
    }
}

/// A point of the lengthened hem.
struct HemPoint {
    /// How far it is from the hem as it was, mm.
    level: f64,
    /// How far it is from the nearer end of its hem, mm along the hem as it was.
    from_end: f64,
}

/// One piece at the three steps.
struct Levels {
    what: String,
    drop_mm: f64,
    /// Step 1: the line of the hem to the waist.
    band: Span,
    /// The blend of this hem, mm: [`BLEND_MM`], or [`BLEND_RUN`] times what its end is
    /// short of the level if that is longer, and [`BLEND_SLACK`].
    blend_mm: f64,
    /// Step 2, at the points of the hem.
    hem: Vec<HemPoint>,
    /// Step 2, the hem to the waist: what step 3 is compared with.
    to_waist: Span,
    /// Step 2 along the chords of the hem, at [`CHORD_PLACES`] places on each.
    chords: Vec<HemPoint>,
    /// Step 2: the most the hem turns at one of its points, degrees, outside the blends.
    turn_deg: f64,
    /// Step 2: the most the hem turns at a point of its blends, its ends left out.
    blend_deg: f64,
    /// Step 2: the points the hem has more than the line of the hem had.
    added: usize,
    /// Step 2: the shortest segment of the hem, mm.
    shortest: f64,
    /// Step 2 along the chords of the hem, to the waist: what the points of step 3 are
    /// compared with.
    chords_to_waist: Span,
    /// Step 3: the opened hem to the waist.
    opened: Span,
}

impl Levels {
    /// The level of the hem outside the blends.
    fn level(&self) -> Span {
        Span::of(
            self.hem
                .iter()
                .filter(|p| p.from_end > self.blend_mm)
                .map(|p| p.level),
        )
    }

    /// The level of the chords of the hem outside the blends.
    fn chords(&self) -> Span {
        Span::of(
            self.chords
                .iter()
                .filter(|p| p.from_end > self.blend_mm)
                .map(|p| p.level),
        )
    }

    /// The level of the hem inside the blends.
    fn blend(&self) -> Span {
        Span::of(
            self.hem
                .iter()
                .filter(|p| p.from_end <= self.blend_mm)
                .map(|p| p.level),
        )
    }

    /// What step 2 does not keep along the chords of the hem and at its turns (M3-T30f).
    fn rough(&self, bad: &mut Vec<String>) {
        let (mm, chords) = (self.drop_mm, self.chords());
        if chords.low < mm - CHORD_MM || chords.high > mm + ROUND_MM {
            bad.push(format!(
                "{}: along its chords the hem is {chords} mm from the line of the hem, not {mm} \
                 − {CHORD_MM} + {ROUND_MM}",
                self.what
            ));
        }
        if self.shortest < SEGMENT_MM {
            bad.push(format!(
                "{}: the hem has a segment of {} mm",
                self.what, self.shortest
            ));
        }
        if self.turn_deg > TURN_DEG {
            bad.push(format!(
                "{}: the hem turns by {:.2}° at a point, outside its blends",
                self.what, self.turn_deg
            ));
        }
    }

    /// One line: the three steps, and the step the hem stops being level at.
    fn report(&self) -> String {
        let mm = self.drop_mm;
        let level = self.level();
        let born = if level.low < mm - LEVEL_MM || level.high > mm + ROUND_MM {
            "the hem stops being level when it is lengthened (step 2)"
        } else if self.opened.low < self.to_waist.low - OPENED_MM
            || self.opened.high > self.to_waist.high + OPENED_MM
        {
            "the hem stops being level when it is opened (step 3)"
        } else {
            "level"
        };
        format!(
            "{}: 1. line of the hem to the waist {}; 2. lengthened by {mm}, to the line of the \
             hem {level} (in the blends {}, along the chords {}; {} points more, turns up to {:.2}°, {:.2}° in \
             the blends), \
             to the waist {}; 3. opened, to the waist {}: {born}",
            self.what,
            self.band,
            self.blend(),
            self.chords(),
            self.added,
            self.turn_deg,
            self.blend_deg,
            self.to_waist,
            self.opened,
        )
    }
}

/// The points of the edges `edges` of `piece`, edge by edge.
fn lines(piece: &PatternPiece, edges: &[usize]) -> Vec<Vec<DVec2>> {
    edges
        .iter()
        .map(|&e| piece.edge_points(e).to_vec())
        .collect()
}

/// How much edge `e` of `piece` faces up: 1 for a level edge with the piece below it (the
/// outline keeps the piece on its left with y down, as `mou_pattern::hem` reads it).
fn facing_up(piece: &PatternPiece, e: usize) -> f64 {
    let points = piece.edge_points(e);
    let chord = points[points.len() - 1] - points[0];
    -chord.x / chord.length().max(1e-300)
}

/// The line of the lengthened hem of the garment of `engine`, and its drop, mm.
fn dropped(engine: &Engine) -> (mou_core::CurveId, f64) {
    (engine.document().edges.drops().next()).expect("a lengthened hem")
}

/// Sets the drop of the hem of the garment of `engine` to `mm` and, if `deg` is given, the fan
/// of its line to that, and settles.
fn lengthen(engine: &mut Engine, mm: f64, deg: Option<f64>) {
    let curve = dropped(engine).0;
    let fan = deg.map(|deg| {
        let deg = Some(deg);
        (Edit::SetHemFan { curve, deg }, EditLabel::SetSpread)
    });
    let drop = (Edit::SetCurveDrop { curve, mm }, EditLabel::SetHemDrop);
    for (edit, label) in std::iter::once(drop).chain(fan) {
        engine
            .apply_line_edit(edit, None, label)
            .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
    }
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// A lengthened hem read against the hem it was.
struct ReadHem {
    /// Its points.
    points: Vec<HemPoint>,
    /// Its chords, at [`CHORD_PLACES`] places on each.
    chords: Vec<HemPoint>,
    /// Its turns, its ends left out: how far from the nearer end, mm along the hem as it
    /// was, and by how much, degrees.
    turns: Vec<(f64, f64)>,
    /// The points it has more than it had.
    added: usize,
    /// Its shortest segment, mm.
    shortest: f64,
}

/// Reads the hems `new_hem` against the hems `old_hem` they were, edge by edge.
fn read_hem(what: &str, old_hem: &[Vec<DVec2>], new_hem: &[Vec<DVec2>]) -> ReadHem {
    let mut read = ReadHem {
        points: Vec::new(),
        chords: Vec::new(),
        turns: Vec::new(),
        added: 0,
        shortest: f64::INFINITY,
    };
    for (old, new) in old_hem.iter().zip(new_hem) {
        assert!(old.len() <= new.len(), "{what}: the points of the hem");
        read.added += new.len() - old.len();
        // Where a point of the new hem is along the old one: the new hem is the old one
        // drawn out, by as much all along as far as this can tell.
        let length = |line: &[DVec2]| line.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        let (was, is) = (length(old), length(new));
        let mut walked = 0.0;
        for (k, w) in new.windows(2).enumerate() {
            let step = w[0].distance(w[1]);
            read.shortest = read.shortest.min(step);
            let at = |share: f64| {
                let along = (walked + share * step) * was / is;
                HemPoint {
                    level: distance(old_hem, w[0].lerp(w[1], share)),
                    from_end: along.min(was - along),
                }
            };
            read.points.push(at(0.0));
            read.chords
                .extend((1..CHORD_PLACES).map(|j| at(f64::from(j) / f64::from(CHORD_PLACES))));
            if k + 2 == new.len() {
                read.points.push(at(1.0));
            } else {
                let (a, b) = (w[1] - w[0], new[k + 2] - w[1]);
                let turn = a.perp_dot(b).atan2(a.dot(b)).to_degrees().abs();
                read.turns.push((at(1.0).from_end, turn));
            }
            walked += step;
        }
    }
    read
}

/// The pieces of the garment at the three steps, and the table.
fn measure(name: &str, size: u32) -> (Vec<Levels>, Engine, PatternView) {
    measure_with(name, size, None)
}

/// As [`measure`], the hem lengthened by `mm` and opened to a fan of `deg` degrees for each
/// piece (if that is given) instead of what the document says, if `long` is
/// `Some((mm, deg))`.
fn measure_with(
    name: &str,
    size: u32,
    long: Option<(f64, Option<f64>)>,
) -> (Vec<Levels>, Engine, PatternView) {
    let mut engine = garment_at(name, size);
    if let Some((mm, deg)) = long {
        lengthen(&mut engine, mm, deg);
    }
    let (hem, drop_mm) = dropped(&engine);
    let view = engine.scene().pattern.view().clone();
    let ids: Vec<(PieceId, String)> = engine
        .document()
        .pieces
        .iter()
        .map(|p| (p.id, p.name.to_owned()))
        .collect();
    let mut all = Vec::new();
    for (id, piece_name) in ids {
        let shown = view.pieces.iter().find(|p| p.id == id).expect("a piece");
        let pattern = &engine.scene().pattern;
        let (outline, hemmed, opened) = (
            pattern.outline(id).expect("an outline"),
            pattern.hemmed(id).expect("lengthened"),
            pattern.opened(id).expect("opened"),
        );
        let what = format!("{name} {size} +{drop_mm} {piece_name}");
        assert!(shown.refused.is_none(), "{what}: {:?}", shown.refused);
        let hems: Vec<usize> = (0..shown.edges.len())
            .filter(|&e| shown.edges[e].curve == hem && shown.edges[e].hem)
            .collect();
        // A piece with no hem along the line (the bodice of the dress) has nothing to read.
        if hems.is_empty() {
            continue;
        }
        // The waist: the free edges that face up (the centres of a half garment are free
        // too, and upright); on the skirt of the dress, which is sewn to its bodice there,
        // the sewn ones.
        let up = |free: bool| -> Vec<usize> {
            (0..shown.edges.len())
                .filter(|&e| {
                    let kind = shown.edges[e].kind;
                    (kind == mou_core::PatternEdgeKind::Free) == free
                        && kind != mou_core::PatternEdgeKind::Dart
                        && shown.edges[e].curve != hem
                        && facing_up(outline, e) > 0.5
                })
                .collect()
        };
        let waist = Some(up(true))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| up(false));
        assert!(!waist.is_empty(), "{what}");
        let (old_hem, old_waist) = (lines(outline, &hems), lines(outline, &waist));
        let new_hem = lines(hemmed, &hems);
        let read = read_hem(&what, &old_hem, &new_hem);
        let along = || {
            new_hem.iter().flat_map(|line| {
                line.windows(2)
                    .flat_map(|w| (0..=64).map(move |k| w[0].lerp(w[1], f64::from(k) / 64.0)))
            })
        };
        let open_waist = lines(opened, &waist);
        let short = (read.points.iter())
            .map(|p| drop_mm - p.level)
            .fold(0.0, f64::max);
        let blend_mm = BLEND_SLACK * BLEND_MM.max(BLEND_RUN * short);
        let most = |held: bool| {
            (read.turns.iter())
                .filter(|&&(from_end, _)| (from_end > blend_mm) == held)
                .map(|t| t.1)
                .fold(0.0, f64::max)
        };
        let (turn_deg, blend_deg) = (most(true), most(false));
        all.push(Levels {
            what,
            drop_mm,
            blend_mm,
            band: Span::of(old_hem.iter().flatten().map(|&p| distance(&old_waist, p))),
            hem: read.points,
            to_waist: Span::of(new_hem.iter().flatten().map(|&p| distance(&old_waist, p))),
            chords: read.chords,
            turn_deg,
            blend_deg,
            shortest: read.shortest,
            added: read.added,
            chords_to_waist: Span::of(along().map(|p| distance(&old_waist, p))),
            opened: Span::of(
                lines(opened, &hems)
                    .iter()
                    .flatten()
                    .map(|&p| distance(&open_waist, p)),
            ),
        });
    }
    (all, engine, view)
}

/// Step 2: lengthened, every hem is at the drop from the line of the hem it was, to
/// [`LEVEL_MM`], but within [`BLEND_MM`] of an end, where it may be short by what the end is;
/// the edges that arrive at the hem are longer by exactly the drop, and the two sides of a
/// seam differ by what they differed.
#[test]
fn a_lengthened_hem_is_level() {
    let mut bad = Vec::new();
    let mut said = String::new();
    for name in GARMENTS {
        let short = short_of(name);
        for size in SIZES {
            let (all, engine, view) = measure(name, size);
            for levels in &all {
                writeln!(said, "{}", levels.report()).expect("text");
                let mm = levels.drop_mm;
                let (level, blend) = (levels.level(), levels.blend());
                if level.low < mm - LEVEL_MM || level.high > mm + ROUND_MM {
                    bad.push(format!(
                        "{}: the hem is {level} mm from the line of the hem, not {mm} ± {LEVEL_MM}",
                        levels.what
                    ));
                }
                levels.rough(&mut bad);
                if blend.low < mm - short || blend.high > mm + ROUND_MM {
                    bad.push(format!(
                        "{}: within {BLEND_MM} mm of its ends the hem is {blend} mm from the \
                         line of the hem, not {mm} − {short} at least",
                        levels.what
                    ));
                }
            }
            // The edges that arrive at the hem: longer by the drop, both sides of a seam alike.
            let pattern = &engine.scene().pattern;
            let grew = |piece: PieceId, edge: u32| {
                let (was, is) = (
                    pattern.outline(piece).expect("an outline"),
                    pattern.hemmed(piece).expect("lengthened"),
                );
                let e = edge as usize;
                (
                    is.edges[e].len_mm - was.edges[e].len_mm,
                    prolonged_mm(is, e),
                )
            };
            let mm = all[0].drop_mm;
            let mut longer = 0;
            for seam in &view.seams {
                let sides = seam.sides.map(|s| grew(s.piece, s.edge));
                for (by, ends) in sides {
                    let count = ends.iter().filter(|&&end| end > 0.0).count();
                    longer += count;
                    let exact = ends
                        .iter()
                        .all(|&end| end == 0.0 || (end - mm).abs() < EXACT_MM);
                    #[allow(clippy::cast_precision_loss)]
                    if !exact || (by - count as f64 * mm).abs() > EXACT_MM {
                        bad.push(format!(
                            "{name} {size}: seam {}: an edge is longer by {by} mm ({ends:?})",
                            seam.label
                        ));
                    }
                }
                if (sides[0].0 - sides[1].0).abs() > SIDES_MM {
                    bad.push(format!(
                        "{name} {size}: seam {}: its sides are longer by {} and {} mm",
                        seam.label, sides[0].0, sides[1].0
                    ));
                }
            }
            assert!(longer >= 2, "{name} {size}: no seam arrives at the hem");
        }
    }
    // Step by step: shown when the test fails, or with `--nocapture`.
    println!("{said}");
    assert!(
        bad.is_empty(),
        "hems that are not level:\n  {}",
        bad.join("\n  ")
    );
}

/// Step 2 at the nine sizes and for every drop of [`DROPS_MM`], on the three skirts and on the
/// whole circle (the circle skirt with a fan of 90° for each piece, as `wheel_golden.rs` pins
/// it): the hem is at the drop from the line of the hem at its points and along its chords,
/// beyond it by [`ROUND_MM`] at the most, and turns by [`TURN_DEG`] at the most outside its
/// blends (M3 review D, M1). Opened, nothing is refused.
#[test]
fn a_hem_has_no_corner_at_any_size_or_drop() {
    let mut bad = Vec::new();
    let mut said = String::new();
    // The three skirts, the dress (M3 review, m4) and the whole circle.
    let more = [("abito", None), ("gonna-ruota", Some(WHOLE_FAN_DEG))];
    for (name, fan) in GARMENTS.map(|name| (name, None)).into_iter().chain(more) {
        for size in ALL_SIZES {
            // Per piece: the most it turns, at which drop, and the most it is beyond the drop.
            let mut worst: Vec<(String, f64, f64, f64)> = Vec::new();
            for mm in DROPS_MM {
                let (all, ..) = measure_with(name, size, Some((mm, fan)));
                for (k, levels) in all.iter().enumerate() {
                    let level = levels.level();
                    if level.low < mm - LEVEL_MM || level.high > mm + ROUND_MM {
                        bad.push(format!(
                            "{}: the hem is {:.5}..{:.5} mm from the line of the hem, not {mm}",
                            levels.what, level.low, level.high
                        ));
                    }
                    levels.rough(&mut bad);
                    if worst.len() <= k {
                        worst.push((levels.what.clone(), 0.0, 0.0, 0.0));
                    }
                    let beyond = (levels.chords().high - mm).max(level.high - mm);
                    if levels.turn_deg > worst[k].1 {
                        (worst[k].1, worst[k].2) = (levels.turn_deg, mm);
                    }
                    worst[k].3 = worst[k].3.max(beyond);
                }
            }
            for (what, turn, at, beyond) in worst {
                let fan = fan.map_or(String::new(), |deg| format!(" at {deg}°"));
                writeln!(
                    said,
                    "{what}{fan}: turns by {turn:.2}° at the most (by {at}), beyond the drop by \
                     {beyond:.2} mm at the most"
                )
                .expect("text");
            }
        }
    }
    println!("{said}");
    assert!(
        bad.is_empty(),
        "hems with a corner, or not level:\n  {}",
        bad.join("\n  ")
    );
}

/// The garments with a piece on the fold whose hem is lengthened, and the drops their hems
/// are read at for the corner at the fold, mm (M3 review, M1).
const ON_THE_FOLD: [&str; 3] = ["gonna-ruota", "gonna-piega", "abito"];
const FOLD_DROPS_MM: [f64; 15] = [
    100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0,
    1400.0, 1500.0,
];

/// The hem leaves a fold square to it within this, degrees, over its first
/// [`FOLD_REACH_MM`].
const FOLD_DEG: f64 = 2.0;
const FOLD_REACH_MM: f64 = 10.0;

/// Across a fold the hem is beyond the drop by this at the most, mm (`HEM_FOLD_ROUND_MM`),
/// over its first [`NEAR_FOLD_MM`].
const FOLD_ROUND_MM: f64 = 3.0 + 1e-3;
const NEAR_FOLD_MM: f64 = 80.0;

/// The end of a hem on a fold is on the line of the fold to this, mm.
const ON_LINE_MM: f64 = 1e-9;

/// The point `mm` along the polyline `line` from its first point (its last, if it is
/// shorter).
fn point_along(line: &[DVec2], mm: f64) -> DVec2 {
    let mut left = mm;
    for w in line.windows(2) {
        let step = w[0].distance(w[1]);
        if step >= left && step > 0.0 {
            return w[0].lerp(w[1], left / step);
        }
        left -= step;
    }
    line[line.len() - 1]
}

/// The hems of the garment `name` at `size`, lengthened by `mm`, where they end on a fold:
/// per end, the piece, how far the hem is from square to the fold over its first
/// [`FOLD_REACH_MM`], degrees, and how far its end is from the line of the fold as the
/// outline has it, mm.
fn at_the_fold(name: &str, size: u32, mm: f64) -> Vec<(String, f64, f64, f64)> {
    let mut engine = garment_at(name, size);
    lengthen(&mut engine, mm, None);
    let hem = dropped(&engine).0;
    let view = engine.scene().pattern.view().clone();
    let mut found = Vec::new();
    for shown in &view.pieces {
        assert!(
            shown.refused.is_none(),
            "{name} {size} +{mm}: {:?}",
            shown.refused
        );
        let pattern = &engine.scene().pattern;
        let (outline, hemmed) = (
            pattern.outline(shown.id).expect("an outline"),
            pattern.hemmed(shown.id).expect("lengthened"),
        );
        let count = shown.edges.len();
        for e in 0..count {
            if shown.edges[e].kind != mou_core::PatternEdgeKind::Fold {
                continue;
            }
            let was = outline.edge_points(e);
            let line = was[was.len() - 1] - was[0];
            let off = |p: DVec2| (p - was[0]).perp_dot(line).abs() / line.length();
            // The hem after the fold, from the corner on, and the hem before it, back from
            // the corner.
            for (other, back) in [((e + 1) % count, false), ((e + count - 1) % count, true)] {
                if !(shown.edges[other].hem && shown.edges[other].curve == hem) {
                    continue;
                }
                let mut points = hemmed.edge_points(other).to_vec();
                if back {
                    points.reverse();
                }
                let corner = points[0];
                let along = point_along(&points, FOLD_REACH_MM) - corner;
                let square = along.dot(line).abs() / (along.length() * line.length());
                // Every point of the fold as lengthened is on the line too.
                let fold_off = (hemmed.edge_points(e).iter())
                    .map(|&p| off(p))
                    .fold(off(corner), f64::max);
                // How far beyond the drop the hem is near the fold: from the old hems and
                // from the old hems turned over the fold.
                let over = |p: DVec2| {
                    let foot = was[0] + line * ((p - was[0]).dot(line) / line.length_squared());
                    2.0 * foot - p
                };
                let old: Vec<Vec<DVec2>> = (0..count)
                    .filter(|&h| shown.edges[h].hem && shown.edges[h].curve == hem)
                    .map(|h| outline.edge_points(h).to_vec())
                    .collect();
                let beyond = (points.iter())
                    .take_while(|p| p.distance(corner) <= NEAR_FOLD_MM)
                    .map(|&p| distance(&old, p).min(distance(&old, over(p))) - mm)
                    .fold(f64::NEG_INFINITY, f64::max);
                let what = format!("{name} {size} +{mm} piece {}", shown.id.0);
                found.push((what, square.asin().to_degrees(), fold_off, beyond));
            }
        }
    }
    found
}

/// A hem that ends on a fold leaves it square (M3 review, M1): the piece goes on beyond the
/// fold, turned over, and a hem that met the fold at any other angle would have a point
/// there once the piece is opened. At the nine sizes and for every drop of
/// [`FOLD_DROPS_MM`], on the garments of [`ON_THE_FOLD`]: within [`FOLD_DEG`] of square over
/// the first [`FOLD_REACH_MM`], the end of the hem on the line of the fold.
#[test]
fn a_hem_leaves_the_fold_square() {
    let mut bad = Vec::new();
    let mut said = String::new();
    for name in ON_THE_FOLD {
        for size in ALL_SIZES {
            let mut worst = (0.0_f64, 0.0);
            let mut furthest = (f64::NEG_INFINITY, 0.0);
            let mut ends = 0;
            for mm in FOLD_DROPS_MM {
                for (what, deg, off, beyond) in at_the_fold(name, size, mm) {
                    ends += 1;
                    if beyond > furthest.0 {
                        furthest = (beyond, mm);
                    }
                    if !(-CHORD_MM..=FOLD_ROUND_MM).contains(&beyond) {
                        bad.push(format!(
                            "{what}: {beyond:.3} mm beyond the drop at the fold"
                        ));
                    }
                    if deg > worst.0 {
                        worst = (deg, mm);
                    }
                    if deg > FOLD_DEG {
                        bad.push(format!("{what}: {deg:.2}° out of square at the fold"));
                    }
                    if off > ON_LINE_MM {
                        bad.push(format!("{what}: {off} mm off the line of the fold"));
                    }
                }
            }
            assert!(ends > 0, "{name} {size}: no hem ends on a fold");
            writeln!(
                said,
                "{name} {size}: out of square at the fold by {:.2}° at the most (by {}), beyond \
                 the drop by {:.2} mm at the most (by {})",
                worst.0, worst.1, furthest.0, furthest.1
            )
            .expect("text");
        }
    }
    println!("{said}");
    assert!(
        bad.is_empty(),
        "hems with a corner at the fold:\n  {}",
        bad.join("\n  ")
    );
}

/// Step 3: opened, every hem is as far from the waist as the line of the hem was, plus the
/// drop, to [`OPENED_MM`] (and less by what its ends are short, as in step 2). What the review
/// measured on the circle skirt; until M3-T30e the opening lifted the front by 4.3 to 4.7 mm
/// half way (546.30, 544.37, 546.07 from the waist at 38, 44, 54).
#[test]
fn an_opened_hem_is_level() {
    let mut bad = Vec::new();
    let mut said = String::new();
    for name in GARMENTS {
        let short = short_of(name);
        for size in SIZES {
            for levels in &measure(name, size).0 {
                writeln!(said, "{}", levels.report()).expect("text");
                let mm = levels.drop_mm;
                let (low, high) = (
                    levels.band.low + mm - short - OPENED_MM,
                    levels.band.high + mm + OPENED_MM,
                );
                if levels.opened.low < low || levels.opened.high > high {
                    bad.push(format!(
                        "{}: the hem as printed is {} mm from the waist, not {low:.2}..{high:.2}",
                        levels.what, levels.opened
                    ));
                }
            }
        }
    }
    println!("{said}");
    assert!(
        bad.is_empty(),
        "printed hems that are not level:\n  {}",
        bad.join("\n  ")
    );
}

/// Step 3 against step 2: the opening leaves the hem as far from the waist as it was. A hem
/// that is not opened is where the lengthening left it, to the bit; the points of an opened
/// one are no nearer to the waist and no farther than the lengthened hem is along its
/// chords, within [`SAME_MM`].
#[test]
fn the_opening_leaves_a_hem_where_it_was() {
    let mut bad = Vec::new();
    let mut said = String::new();
    for name in GARMENTS {
        for size in SIZES {
            for levels in &measure(name, size).0 {
                let (was, is) = (levels.chords_to_waist, levels.opened);
                writeln!(
                    said,
                    "{}: lengthened, along its chords {was} mm from the waist; opened {is}",
                    levels.what
                )
                .expect("text");
                if name == "gonna-ruota" {
                    if is.low < was.low - SAME_MM || is.high > was.high + SAME_MM {
                        bad.push(format!(
                            "{}: opened, the hem is {is} mm from the waist; it was {was}",
                            levels.what
                        ));
                    }
                } else if (is.low, is.high) != (levels.to_waist.low, levels.to_waist.high) {
                    bad.push(format!(
                        "{}: not opened, and its hem is {is} mm from the waist, not {}",
                        levels.what, levels.to_waist
                    ));
                }
            }
        }
    }
    println!("{said}");
    assert!(
        bad.is_empty(),
        "hems that the opening moved:\n  {}",
        bad.join("\n  ")
    );
}
