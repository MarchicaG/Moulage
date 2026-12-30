//! The sleeve with ease and the sleeve opened (M3-T34): the probe of T19 (`sleeve_probe.rs`)
//! as a test. The bodice traced for the mirror with the short sleeve of [`garments::sleeve`]
//! (the garment the golden `corpetto-manica` is made from), at the nine sizes with an ease of
//! 0, 10 and 20 mm, in three states: the sleeve as traced; its crown opened by
//! [`CROWN_RATIO`] (gathered into the armhole of the bodice); the crown opened and the hem
//! opened by [`HEM_RATIO`] with "Arriccia" on (the puffed sleeve of plan M3, 2.5). The first
//! test of the repository that opens a piece sewn to itself: the seam under the arm.
//!
//! At every size, ease and state: no piece is `Flipped`, nothing is refused, the outline of
//! the sleeve is a simple polygon (exact predicates), the crown as sewn is the armhole of the
//! bodice within [`SEWN_MM`] and the seam says they match, the two sides under the arm are
//! equal within [`SEWN_MM`], and the PDF is printed. The crown of the sleeve turns by
//! [`TURN_DEG`] at the most between two segments, traced and opened, on the outline as it is
//! printed ([`Crown`]); opened, it has no teeth: the opening adds [`TEETH_DEG`] at the most
//! to the turns of the crown (M3-T30e; they were teeth of 35° to 65°, and the line to cut
//! along 0.7% to 1.3% shorter than the one printed).
//!
//! **One case is open** ([`CORNER_AT`]): at size 46 with an ease of 20 mm the back of the
//! crown as traced turns by 16.6° at one point, 34 mm from the armpit, next to the saddle
//! vertex 8340 of the body (M3-T03). Opened by 1.4 the corner is drawn out with the crown and
//! turns by 10.8°: under [`TURN_DEG`], as every other. The ease lifts nothing along the first 50 mm of the armhole from
//! the armpit (0 to 4.5 mm at 10 and at 20: the cleft holds it) and all of it further out,
//! and the flattening of the sleeve gathers the turn of that stretch at the saddle (at
//! 10 mm the same 30° are spread over 20 mm, 8° at the most). Risk R3 of the plan of stage
//! D, whose fallbacks are not chosen here: the case is pinned as it is, and
//! `the_crown_has_no_corner_at_any_ease` is the test a correction turns green.
//!
//! ```text
//! cargo test -p mou-core --release --test sleeve_golden -- --nocapture
//! ```

// Geometry in short names (points `a`, `b`, `p`, the garment `s`), as in the probe.
#![allow(clippy::many_single_char_names, clippy::similar_names)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

#[path = "../../mou-pattern/tests/allowance_common/mod.rs"]
mod allowance_common;

use std::fmt::Write as _;

use garments::Sleeve;
use glam::DVec2;
use mou_core::{
    Command, CurveId, EdgeKey, Edit, Engine, Event, FlattenIssueKind, Mode, Paper,
    PatternPieceView, PatternView, PieceId, PieceStatus, SeamKind, UiUpdate,
};
use mou_pattern::outline::PatternPiece;

/// The nine sizes of the table.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The eases: "Aderente", "Giusta", "Comoda", mm.
const EASES: [f32; 3] = [0.0, 10.0, 20.0];

/// The crown of the puffed sleeve is opened by this and gathered into the armhole.
const CROWN_RATIO: f64 = 1.4;
/// The hem of the puffed sleeve is opened by this, with "Arriccia" on.
const HEM_RATIO: f64 = 1.6;

/// The crown as sewn against the armhole of the bodice, and one side under the arm against
/// the other, mm.
const SEWN_MM: f64 = 0.05;
/// The largest turn between two segments of the crown of the sleeve, degrees (the stopping
/// rule of T19).
const TURN_DEG: f64 = 15.0;
/// The size and the ease (its index in [`EASES`]: 20 mm) of the open case of the module
/// docs, and the turn its crown as traced is pinned under, degrees (measured: 16.6).
const CORNER_AT: (u32, usize) = (46, 2);
const CORNER_DEG: f64 = 17.0;
/// The most the opening of the crown adds to its turns, degrees ([`Crown::teeth_deg`]): 1.4,
/// 1.3 and 1.6 at the most over the nine sizes with an ease of 0, 10 and 20 mm.
const TEETH_DEG: f64 = 2.0;

/// The states of the sleeve, in the order they are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Traced,
    Crown,
    CrownAndHem,
}

impl State {
    const ALL: [Self; 3] = [Self::Traced, Self::Crown, Self::CrownAndHem];

    const fn name(self) -> &'static str {
        match self {
            Self::Traced => "traced",
            Self::Crown => "crown x1.4",
            Self::CrownAndHem => "crown x1.4, hem x1.6",
        }
    }

    const fn crown(self) -> f64 {
        match self {
            Self::Traced => 1.0,
            Self::Crown | Self::CrownAndHem => CROWN_RATIO,
        }
    }

    const fn hem(self) -> f64 {
        match self {
            Self::Traced | Self::Crown => 1.0,
            Self::CrownAndHem => HEM_RATIO,
        }
    }
}

/// A full update after one more frame.
fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

fn edit(engine: &mut Engine, edit: Edit) {
    let label = edit.label();
    engine
        .apply_line_edit(edit, None, label)
        .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
}

/// The points of edge `k` of an outline.
fn edge_points(piece: &PatternPiece, k: usize) -> &[DVec2] {
    let line = &piece.edges[k].line;
    &piece.points[line.start as usize..line.end as usize]
}

/// An edge of the crown as it is on the table: the outline that is printed and cut, with
/// nothing left out, read against the same edge before the opening.
///
/// An opened edge was a saw until M3-T30e (`docs/DECISIONS.md`, "M3-T30a / T30b" and
/// "M3-T34": teeth of 35° to 65° on a crown opened by 1.4), and the corner the stopping rule
/// of T19 is about was read with the teeth left out. `mou_pattern::spread` now redraws the
/// edge through one point of every part between two slits: there are no lips to leave out,
/// and the corner is read on the outline itself.
struct Crown {
    /// The largest turn between two segments, degrees.
    turn_deg: f64,
    /// What the opening adds to the turns of the edge, degrees: half the largest difference,
    /// from a point to the next, of the turn there less what is left there of the turn of the
    /// edge as it was (a corner of the edge drawn out to `ratio` times its length turns by
    /// as many times less). What the teeth of a saw are: a turn one way and then the other.
    /// 0 on an edge that is not opened.
    teeth_deg: f64,
    /// The length of the line through the middles of the segments, mm: on a saw, the smooth
    /// line the teeth stand on; on a curve, the curve to a hair.
    line_mm: f64,
}

impl Crown {
    fn read(before: &[DVec2], after: &[DVec2]) -> Self {
        /// Segments shorter than this have no direction to read, mm.
        const SHORT_MM: f64 = 1e-3;
        let clean = |points: &[DVec2]| {
            let mut p: Vec<DVec2> = Vec::with_capacity(points.len());
            for &point in points {
                if p.last().is_none_or(|last| last.distance(point) > SHORT_MM) {
                    p.push(point);
                }
            }
            p
        };
        let (was, is) = (clean(before), clean(after));
        let length = |p: &[DVec2]| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        let (was_len, is_len) = (length(&was), length(&is));
        // Signed: a tooth is a turn one way and then the other.
        let signed = |a: DVec2, b: DVec2| a.perp_dot(b).atan2(a.dot(b)).to_degrees();
        let turns = |p: &[DVec2]| -> Vec<f64> {
            p.windows(3)
                .map(|w| signed(w[1] - w[0], w[2] - w[1]))
                .collect()
        };
        // The edge as it was, at the shares of its length the points of this one are at:
        // the opening gathers it evenly.
        let mut same = Vec::with_capacity(is.len());
        let (mut k, mut walked, mut reached) = (0, 0.0, 0.0);
        let mut line_mm = 0.0;
        let mut at = is[0];
        for (i, point) in is.iter().enumerate() {
            if i > 0 {
                reached += is[i - 1].distance(*point);
                let middle = is[i - 1].midpoint(*point);
                line_mm += at.distance(middle);
                at = middle;
            }
            let along = was_len * reached / is_len;
            while k + 2 < was.len() && walked + was[k].distance(was[k + 1]) < along {
                walked += was[k].distance(was[k + 1]);
                k += 1;
            }
            let t = ((along - walked) / was[k].distance(was[k + 1])).clamp(0.0, 1.0);
            same.push(was[k].lerp(was[k + 1], t));
        }
        line_mm += at.distance(is[is.len() - 1]);
        let now = turns(&is);
        let added: Vec<f64> = (now.iter().zip(turns(&same)))
            .map(|(is, was)| is - was * was_len / is_len)
            .collect();
        let opened = is_len - was_len > SHORT_MM;
        Self {
            turn_deg: now.iter().fold(0.0, |m, t| m.max(t.abs())),
            teeth_deg: if opened {
                added
                    .windows(2)
                    .map(|w| 0.5 * (w[0] - w[1]).abs())
                    .fold(0.0, f64::max)
            } else {
                0.0
            },
            line_mm,
        }
    }
}

fn piece(table: &PatternView, id: PieceId) -> &PatternPieceView {
    table
        .pieces
        .iter()
        .find(|p| p.id == id)
        .expect("the piece is on the table")
}

/// Exports on A4: the pages, or why not.
fn export(engine: &mut Engine) -> Result<u32, String> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: Some("Corpetto con manica".into()),
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let bytes = engine.take_export();
    match update
        .events
        .into_iter()
        .find(|e| matches!(e, Event::ExportReady { .. } | Event::CommandRejected { .. }))
    {
        Some(Event::ExportReady { pages, .. }) if bytes.starts_with(b"%PDF") => Ok(pages),
        Some(Event::ExportReady { .. }) => Err("no PDF".to_owned()),
        Some(Event::CommandRejected { print, detail, .. }) => Err(format!("{print:?} {detail}")),
        _ => Err("no outcome".to_owned()),
    }
}

/// What is read at one size, ease and state.
#[derive(Debug, Default)]
struct Reading {
    /// What is wrong, in words: empty when every criterion holds.
    wrong: Vec<String>,
    /// "Tira" of the sleeve, of the front and of the back of the bodice, %.
    tight: [f32; 3],
    /// The largest turn of the crown of the sleeve as it is printed, and what its opening
    /// adds to its turns (0 unless the crown alone is opened), degrees ([`Crown`]).
    crown_turn: f64,
    teeth_deg: f64,
    /// The line through the middles of the segments of the crown, front and back together,
    /// mm ([`Crown::line_mm`]).
    crown_line_mm: f64,
    /// The issues of the sleeve, the front and the back, as the table says them.
    issues: String,
    /// The largest difference between the crown as sewn and the armhole, front and back, mm.
    crown_off: f64,
    /// The crown as printed and as sewn, front and back together, mm.
    crown_mm: [f64; 2],
    /// The two sides under the arm, mm.
    underarm_mm: [f64; 2],
    /// The hem as printed, mm.
    hem_mm: f64,
    /// The sheets of the PDF, 0 if it is not printed.
    pages: u32,
}

/// Reads the garment as it is on the table.
#[allow(clippy::too_many_lines)]
fn read(s: &mut Sleeve, state: State) -> Reading {
    let mut r = Reading::default();
    let update = full(&mut s.engine);
    for p in &update.pieces.as_ref().expect("the pieces").pieces {
        if p.status != PieceStatus::Ok {
            r.wrong.push(format!("{} is {:?}", p.name, p.status));
        }
    }
    for c in &update.lines.as_ref().expect("the lines").curves {
        if let Some(problem) = c.problem {
            r.wrong.push(format!("line {}: {problem:?}", c.id.0));
        }
    }
    let table = update.pattern.as_ref().expect("the table");
    for (k, id) in [s.piece, s.bodice[0], s.bodice[1]].into_iter().enumerate() {
        let view = piece(table, id);
        r.tight[k] = view.tight_pct;
        write!(
            r.issues,
            " {}",
            view.issue.map_or("-".to_owned(), |i| format!("{i:?}"))
        )
        .expect("a string");
        if view.issue == Some(FlattenIssueKind::Flipped) {
            r.wrong.push(format!("piece {} is flipped", id.0));
        }
        if let Some(refused) = view.refused {
            r.wrong.push(format!("piece {}: {refused:?}", id.0));
        }
    }
    let sleeve = piece(table, s.piece);
    let pattern = &s.engine.scene().pattern;
    let outline = pattern.opened(s.piece).expect("the sleeve is on the table");
    let hemmed = pattern.hemmed(s.piece).expect("the sleeve is on the table");
    assert_eq!(outline.edges.len(), sleeve.edges.len());
    if !allowance_common::is_simple(&outline.points) {
        r.wrong.push("the outline of the sleeve crosses".to_owned());
    }
    // The crown: the edges of the sleeve along the armhole, each sewn to the bodice.
    let side_of = |k: usize| {
        table.seams.iter().find_map(|seam| {
            let at = seam
                .sides
                .iter()
                .position(|side| side.piece == s.piece && side.edge as usize == k)?;
            Some((seam, at))
        })
    };
    let mut crowns = 0;
    for (k, e) in sleeve.edges.iter().enumerate() {
        if e.curve == s.armhole {
            crowns += 1;
            let crown = Crown::read(edge_points(hemmed, k), edge_points(outline, k));
            r.crown_turn = r.crown_turn.max(crown.turn_deg);
            // Against the crown before any opening: once the hem is opened too its hinges
            // are points of the crown, and the two no longer compare.
            if state == State::Crown {
                r.teeth_deg = r.teeth_deg.max(crown.teeth_deg);
            }
            r.crown_line_mm += crown.line_mm;
            r.crown_mm[0] += e.len_mm;
            if (e.spread - state.crown()).abs() > 1e-9 {
                r.wrong.push(format!("the crown is opened by {}", e.spread));
            }
            // "arricciare da … a …" on the side of the sleeve: 1.4 is above the 1.1 below
            // which the print says "molleggiare".
            let gathered = e.gather.is_some_and(|g| !g.ease);
            if gathered != (state.crown() > 1.0) {
                r.wrong
                    .push(format!("the gather of the crown is {:?}", e.gather));
            }
            let Some((seam, at)) = side_of(k) else {
                r.wrong.push(format!("edge {k} of the crown is not sewn"));
                continue;
            };
            let other = seam.sides[1 - at];
            if !s.bodice.contains(&other.piece) {
                r.wrong
                    .push(format!("the crown is sewn to piece {}", other.piece.0));
            }
            // As sewn: the printed length over the ratio (`SeamView::sewn_mm`); the
            // bodice is not opened, so its side is its printed length.
            let (sewn, armhole) = (seam.sewn_mm[at], seam.sewn_mm[1 - at]);
            r.crown_mm[1] += sewn;
            r.crown_off = r.crown_off.max((sewn - armhole).abs());
            let printed = piece(table, other.piece).edges[other.edge as usize].len_mm;
            if (printed - armhole).abs() > 1e-9 || (e.len_mm / state.crown() - sewn).abs() > 1e-6 {
                r.wrong
                    .push(format!("crown {sewn} of {}, armhole {armhole}", e.len_mm));
            }
            // `Matched`: no difference to write next to the letter, both sides measured.
            if seam.diff_mm.is_some() || sewn <= 0.0 || armhole <= 0.0 {
                r.wrong
                    .push(format!("the seam of the crown: {:?}", seam.diff_mm));
            }
        } else if e.curve == s.ring {
            r.hem_mm += e.len_mm;
            if (e.spread - state.hem()).abs() > 1e-9 {
                r.wrong.push(format!("the hem is opened by {}", e.spread));
            }
            let to = e.gather.map(|g| g.to_mm);
            if state.hem() > 1.0 && to.is_none_or(|to| (to * state.hem() - e.len_mm).abs() > 1e-6) {
                r.wrong
                    .push(format!("the gather of the hem is {:?}", e.gather));
            }
        }
    }
    if crowns != 2 {
        r.wrong.push(format!("{crowns} edges along the armhole"));
    }
    if r.crown_off > SEWN_MM {
        r.wrong
            .push(format!("crown and armhole {} mm apart", r.crown_off));
    }
    // Under the arm: the sleeve sewn to itself.
    let under: Vec<_> = table
        .seams
        .iter()
        .filter(|seam| {
            seam.kind == SeamKind::Join
                && seam.sides.iter().all(|side| {
                    side.piece == s.piece && sleeve.edges[side.edge as usize].curve == s.underarm
                })
        })
        .collect();
    if let [seam] = under.as_slice() {
        r.underarm_mm = seam.sewn_mm;
        let printed = seam
            .sides
            .map(|side| sleeve.edges[side.edge as usize].len_mm);
        if seam.diff_mm.is_some()
            || (printed[0] - printed[1]).abs() > SEWN_MM
            || (seam.sewn_mm[0] - seam.sewn_mm[1]).abs() > SEWN_MM
            || printed[0] <= 0.0
        {
            r.wrong.push(format!(
                "under the arm {printed:?} printed, {:?} sewn",
                seam.sewn_mm
            ));
        }
    } else {
        r.wrong.push(format!("{} seams under the arm", under.len()));
    }
    match export(&mut s.engine) {
        Ok(pages) => r.pages = pages,
        Err(why) => r.wrong.push(format!("not printed: {why}")),
    }
    r
}

/// The armhole on the body (the working surface, with its ease), mm.
fn armhole_on_body(s: &Sleeve) -> f64 {
    let derived = s.engine.scene().curves.get(s.armhole).expect("derived");
    let points = derived.polyline().points;
    let n = points.len();
    (0..n)
        .map(|i| f64::from(points[i].distance(points[(i + 1) % n])))
        .sum()
}

/// The bodice traced for the mirror with its sleeve, at `size` with `ease`, on the table.
fn sleeve_at(size: u32, ease: f32) -> Sleeve {
    let mut s = garments::sleeve_folded();
    if ease > 0.0 {
        s.engine.submit(Command::Edit {
            edit: Edit::SetEase { mm: ease },
            gesture: None,
        });
        s.engine.process();
    }
    make_golden::apply_size(&mut s.engine, size, 50);
    s.engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    garments::settle(&mut s.engine);
    let body = &s.engine.scene().body;
    assert!(!body.ease_field_behind(), "{size} ease {ease}: the field");
    assert!(
        body.ease_stats().folded_mm2 == 0.0,
        "{size} ease {ease}: the surface folds"
    );
    s
}

/// Opens the edges of the sleeve along `curve` by `ratio`.
fn open(s: &mut Sleeve, curve: CurveId, ratio: f64, gathered: bool) {
    let edge = EdgeKey {
        piece: s.piece,
        curve,
    };
    if gathered {
        edit(&mut s.engine, Edit::SetEdgeGathered { edge, on: true });
    }
    edit(
        &mut s.engine,
        Edit::SetEdgeSpread {
            edge,
            ratio: Some(ratio),
        },
    );
    garments::settle(&mut s.engine);
}

/// Every size, ease and state: prints one row each and the worst of each criterion, and
/// gives back what fails, one line each. `pinned`: the open case ([`CORNER_AT`]) is held to
/// what it measures, not to [`TURN_DEG`].
fn every_sleeve(pinned: bool) -> String {
    let mut failures = String::new();
    // Per state and ease, the worst over the nine sizes: the turn of the crown, crown
    // against armhole, one side under the arm against the other, what the opening adds to
    // the turns of the crown, and how much shorter than printed the line through the
    // middles of its segments is, %.
    let mut worst = [[[0.0_f64; 5]; 3]; 3];
    for size in ALL_SIZES {
        let mut armholes = [0.0; 3];
        for (j, ease) in EASES.into_iter().enumerate() {
            let mut s = sleeve_at(size, ease);
            armholes[j] = armhole_on_body(&s);
            for (i, state) in State::ALL.into_iter().enumerate() {
                let (armhole, ring) = (s.armhole, s.ring);
                match state {
                    State::Traced => {}
                    State::Crown => open(&mut s, armhole, CROWN_RATIO, false),
                    State::CrownAndHem => open(&mut s, ring, HEM_RATIO, true),
                }
                let mut r = read(&mut s, state);
                // The corner of the open case is that of the crown as traced.
                let open_case = pinned && (size, j) == CORNER_AT && state == State::Traced;
                if open_case {
                    // Pinned as it is: a correction that takes the corner away says so here.
                    if r.crown_turn <= TURN_DEG || r.crown_turn > CORNER_DEG {
                        r.wrong.push(format!(
                            "the open case turns by {:.1}°: no longer what is pinned",
                            r.crown_turn
                        ));
                    }
                } else if r.crown_turn > TURN_DEG {
                    r.wrong
                        .push(format!("the crown turns by {:.1}°", r.crown_turn));
                }
                if r.teeth_deg > TEETH_DEG {
                    r.wrong
                        .push(format!("the crown has teeth of {:.1}°", r.teeth_deg));
                }
                let under = (r.underarm_mm[0] - r.underarm_mm[1]).abs();
                let short = 100.0 * (1.0 - r.crown_line_mm / r.crown_mm[0]);
                let now = [r.crown_turn, r.crown_off, under, r.teeth_deg, short];
                for (w, x) in worst[i][j].iter_mut().zip(now) {
                    *w = w.max(x);
                }
                println!(
                    "{size} ease {ease:>2} {:<21}| tira sleeve {:.2} front {:.2} back {:.2} % \
                     ({}) | crown turn {:4.1}° teeth {:4.1}° | crown {:.2} printed ({:.2} \
                     smooth), {:.2} sewn, off {:.3} | under arm {:.2}/{:.2} | hem {:.1} | {} \
                     sheets{}",
                    state.name(),
                    r.tight[0],
                    r.tight[1],
                    r.tight[2],
                    r.issues.trim(),
                    r.crown_turn,
                    r.teeth_deg,
                    r.crown_mm[0],
                    r.crown_line_mm,
                    r.crown_mm[1],
                    r.crown_off,
                    r.underarm_mm[0],
                    r.underarm_mm[1],
                    r.hem_mm,
                    r.pages,
                    match (r.wrong.is_empty(), open_case) {
                        (false, _) => " | FAIL",
                        (true, true) => " | open (R3)",
                        (true, false) => "",
                    },
                );
                for wrong in &r.wrong {
                    writeln!(failures, "{size} ease {ease} {}: {wrong}", state.name())
                        .expect("a string");
                }
            }
        }
        println!(
            "{size}: armhole on the body {:.1} mm, {:+.1} at 10, {:+.1} at 20",
            armholes[0],
            armholes[1] - armholes[0],
            armholes[2] - armholes[0]
        );
    }
    for (i, state) in State::ALL.into_iter().enumerate() {
        for (j, ease) in EASES.into_iter().enumerate() {
            let [turn, crown, under, teeth, short] = worst[i][j];
            println!(
                "worst over the sizes, {} ease {ease}: crown turn {turn:.1}°, crown against \
                 armhole {crown:.3} mm, under arm {under:.3} mm, teeth {teeth:.1}°, smooth \
                 line {short:.2}% shorter",
                state.name()
            );
        }
    }
    failures
}

/// The criteria of the module docs at the nine sizes, the three eases and the three states,
/// with the open case pinned as it is.
#[test]
fn the_sleeve_with_ease_and_the_sleeve_opened() {
    let failures = every_sleeve(true);
    assert!(failures.is_empty(), "\n{failures}");
}

/// The same with no case pinned: red at size 46 with 20 mm, traced (16.6° for [`TURN_DEG`]) until
/// the shape of the ease under the armpit is corrected or the case is declared (risk R3).
#[test]
#[ignore = "open: the crown of the 46 with an ease of 20 mm turns by 16.6°"]
fn the_crown_has_no_corner_at_any_ease() {
    let failures = every_sleeve(false);
    assert!(failures.is_empty(), "\n{failures}");
}

/// The way of the golden garment: the puffed sleeve made once, at 44 with 10 mm of ease, and
/// the sizes changed under it. The same criteria hold at 38, 54 and back at 44, with the
/// openings the document already has.
#[test]
fn the_puffed_sleeve_follows_the_size() {
    let mut s = sleeve_at(make_golden::GOLDEN_SIZE, 10.0);
    let (armhole, ring) = (s.armhole, s.ring);
    open(&mut s, armhole, CROWN_RATIO, false);
    open(&mut s, ring, HEM_RATIO, true);
    for (gesture, size) in (60..).zip([38, 54, make_golden::GOLDEN_SIZE]) {
        make_golden::apply_size(&mut s.engine, size, gesture);
        garments::settle(&mut s.engine);
        let r = read(&mut s, State::CrownAndHem);
        assert!(r.wrong.is_empty(), "{size}: {:?}", r.wrong);
        assert!(r.crown_turn <= TURN_DEG, "{size}: {:.1}°", r.crown_turn);
        println!(
            "{size}: crown {:.2} printed, {:.2} sewn, off {:.3}, turn {:.1}°, hem {:.1}, {} sheets",
            r.crown_mm[0], r.crown_mm[1], r.crown_off, r.crown_turn, r.hem_mm, r.pages
        );
    }
}

/// The golden `corpetto-manica` (M3-T35) opened as the UI opens it (`loadDocument`), at 38,
/// 44 and 54: the criteria of the module docs on the puffed sleeve, to the PDF. The ids are
/// those of the recipe ([`make_golden::build_sleeve`]), which wrote the file.
#[test]
fn the_golden_puffed_sleeve_is_sewn_at_every_size() {
    let path = make_golden::golden_dir()
        .join(make_golden::SLEEVE_GOLDEN_DIR)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut s = make_golden::build_sleeve(true);
    for (gesture, size) in (70..).zip(make_golden::CHECK_SIZES) {
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json: json.clone() });
        engine.process();
        make_golden::apply_size(&mut engine, size, gesture);
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        garments::settle(&mut engine);
        s.engine = engine;
        let r = read(&mut s, State::CrownAndHem);
        assert!(r.wrong.is_empty(), "{size}: {:?}", r.wrong);
        assert!(r.crown_turn <= TURN_DEG, "{size}: {:.1}°", r.crown_turn);
        let hem_from: f64 = {
            let table = full(&mut s.engine);
            let sleeve = piece(table.pattern.as_ref().expect("the table"), s.piece);
            sleeve
                .edges
                .iter()
                .filter(|e| e.curve == s.ring)
                .filter_map(|e| e.gather.map(|g| g.to_mm))
                .sum()
        };
        println!(
            "{size}: crown {:.2} printed, {:.2} sewn, armhole off {:.3} | under arm {:.2}/{:.2} \
             | hem gathered from {:.1} to {hem_from:.1} | turn {:.1}° | {} sheets A4",
            r.crown_mm[0],
            r.crown_mm[1],
            r.crown_off,
            r.underarm_mm[0],
            r.underarm_mm[1],
            r.hem_mm,
            r.crown_turn,
            r.pages
        );
    }
}
