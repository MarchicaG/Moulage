//! Proposed darts on the reference bodice (M3-T38): the check that decides whether "Proponi
//! una pince" is switched on.
//!
//! The front of the bodice of `tests/golden/` **without its two darts** pulls by 18–21%
//! (`flatten_golden.rs`, `WITHOUT_DARTS`); with the two darts drawn by hand, by 6.7–9.4%
//! (`MEASURED`). Here the darts are proposed instead ([`DartProposer`]), and accepted as the
//! core will accept them (M3-T39): two nodes at the two points of the body the proposal
//! gives, the mouth attached to the line of the rim it is on, a taut line between them. Then
//! the piece is cut and flattened again, and what is measured is that piece, not the trial.
//!
//! What is pinned:
//!
//! - **the check of the plan** ([`proposed_darts_against_those_drawn_by_hand`]): a dart is
//!   asked for twice, and what is proposed is accepted; the front should then pull by no
//!   more than [`COUNTER_POINTS`] above the front with its darts drawn by hand, at the three
//!   sizes. **It does not at 54** ([`WITHIN`]): one dart is proposed, not two, and one dart
//!   is 1.0 to 1.6 points short of two. See [`ASKED_TWICE`];
//! - **the line that is drawn is the dart that was tried**: the taut line between the two
//!   points gives a mouth within [`ACCEPTED_MOUTH_MM`] and a piece that pulls within
//!   [`ACCEPTED_POINTS`] of what the trial along the edges said;
//! - **an accepted dart at the other sizes** ([`an_accepted_dart_at_the_nine_sizes`], risk
//!   R4 of the plan): how many of them stop the print;
//! - the same bytes however the work is split; no proposal for a piece that does not pull,
//!   for one that is opened, from a centre, from a lip; the centre kept straight in the
//!   trials of a piece on the fold.
//!
//! Kept here for the reason `flatten_golden.rs` is: this crate is the first that has the
//! documents, the engine and the pieces together.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::{DVec3, Vec3A};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::scene::path_point_anchor;
use mou_core::{CurveId, CurveKind, Document, Edit, EditLabel, Engine, NodeId};
use mou_pattern::darts::{
    APEX_APART_MM, APEX_CLEARANCE_MM, APEX_NEAREST_MM, DartCandidate, DartExclusion, DartInput,
    DartProposal, DartProposer, DartRefusal, DartStage, MAX_CANDIDATES, MIN_MOUTH_MM, MIN_RELIEF,
    MOUTH_CLEAR_MM,
};
use mou_pattern::flatten::checks::{TIGHT_LIMIT, TIGHT_NOTE};
use mou_pattern::flatten::{FlatPiece, FlatShape, FlattenJob};
use mou_pattern::outline::{Contact, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Runs the engine until every line is exact and the cut is made.
fn settle(engine: &mut Engine) {
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
}

fn apply(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine
        .apply_line_edit(edit, None, label)
        .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
}

/// The lines of the bodice, in the order the recipe draws them, that are the two darts of
/// the front: from the waist and from the side seam (`flatten_golden.rs`).
const FRONT_DARTS: [usize; 2] = [7, 8];

/// A new engine with `garment` on the body of `size`, without the lines `without` of the
/// document (positions in the order the recipe draws them): darts.
fn garment_without(garment: Garment, without: &[usize], size: u32) -> Engine {
    let mut engine = Engine::new();
    let doc = document(garment);
    replay(&mut engine, &doc);
    for &line in without {
        let curve = doc.lines.curve_at(line);
        assert_eq!(curve.nodes.len(), 2, "a dart");
        apply(
            &mut engine,
            Edit::RemoveCurve { id: curve.id },
            EditLabel::DeleteLine,
        );
    }
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    settle(&mut engine);
    engine
}

/// The front of a garment: its mesh, where its vertices are, its pattern, and its rim arcs
/// along the centre front.
struct Front {
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    flat: FlatPiece,
    centre: Vec<u32>,
}

/// The front of the garment of `engine`, flattened; with `on_the_fold`, with its centre kept
/// straight.
fn front_of(job: &mut FlattenJob, engine: &Engine, on_the_fold: bool) -> Front {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let piece = engine
        .document()
        .pieces
        .iter()
        .find(|piece| piece.name == "Davanti")
        .expect("the front");
    let seed = body.surface_point(piece.seed).expect("a seed on the body");
    let region = cut.region_at(seed).expect("a region under the seed");
    let mut mesh = PieceMesh::new();
    assert_eq!(
        extract(cut, region, &mut PieceWorkspace::new(), &mut mesh),
        Ok(())
    );
    let mut pos = Vec::new();
    mesh.positions(body.topology(), body.positions(), &mut pos);
    // The centre front: the stretches on the plane of symmetry of the body.
    let centre: Vec<u32> = (0u32..)
        .zip(&mesh.rim_arcs)
        .filter(|(i, arc)| {
            arc.kind != RimKind::Dart
                && mesh
                    .arc_vertices(*i as usize)
                    .all(|v| pos[v as usize].x.abs() < 1.0)
        })
        .map(|(i, _)| i)
        .collect();
    assert!(!centre.is_empty(), "a half garment has a centre");
    let straight: &[u32] = if on_the_fold { &centre } else { &[] };
    let shape = FlatShape { straight };
    assert_eq!(job.start_shaped(&mesh, &pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    Front {
        mesh,
        pos,
        flat: job.flat().clone(),
        centre,
    }
}

impl Front {
    /// What a proposal is asked of: no dart from the centre front.
    fn input(&self) -> DartInput<'_> {
        DartInput {
            mesh: &self.mesh,
            pos: &self.pos,
            flat: &self.flat,
            straight: &[],
            barred: &self.centre,
            opened: false,
        }
    }

    /// How much the piece pulls, in %.
    fn tight(&self) -> f32 {
        100.0 * self.flat.tight
    }

    /// The darts of the piece: mouth and apex on the body, and how wide the mouth is flat.
    fn darts(&self) -> Vec<(DVec3, DVec3, f64)> {
        let rim = &self.mesh.rim;
        let at = |k: u32| self.pos[rim[k as usize % rim.len()] as usize];
        self.flat
            .darts
            .iter()
            .map(|dart| {
                let lip = &self.mesh.rim_arcs[dart.arc as usize];
                let mate = &self.mesh.rim_arcs[dart.mate as usize];
                // The apex is where the two lips meet.
                if mate.rim.end as usize % rim.len() == lip.rim.start as usize % rim.len() {
                    (at(lip.rim.end), at(lip.rim.start), dart.mouth_mm)
                } else {
                    (at(lip.rim.start), at(lip.rim.end), dart.mouth_mm)
                }
            })
            .collect()
    }

    /// Whether the piece cannot be printed: turned over, overlapping, or with an outline that
    /// crosses itself.
    fn stops_the_print(&self) -> bool {
        let mut drawn = PatternPiece::new();
        outline(
            &self.mesh,
            &self.flat,
            &mut OutlineWorkspace::new(),
            &mut drawn,
        );
        self.flat.issue.is_some_and(|issue| issue.blocks_print())
            || drawn.is_empty()
            || drawn.contact == Contact::Crossing
    }
}

/// The whole search, in one go.
fn propose(
    proposer: &mut DartProposer,
    input: &DartInput<'_>,
) -> Result<DartProposal, DartRefusal> {
    let started = proposer.start(input);
    assert_eq!(started.is_err(), proposer.is_done());
    assert_eq!(started.err(), proposer.refusal());
    assert!(proposer.advance(u32::MAX));
    match (proposer.best(), proposer.refusal()) {
        (Some(&dart), None) => Ok(dart),
        (None, Some(refusal)) => Err(refusal),
        other => panic!("a proposal or a refusal: {other:?}"),
    }
}

/// Accepts `dart` as the core will (M3-T39): a node at its mouth, attached to the line of
/// the rim the mouth is on; a node at its apex; a taut line between the two. Returns the
/// line.
fn accept(engine: &mut Engine, dart: &DartProposal) -> CurveId {
    let [mouth, apex] = dart.on_body.expect("a piece of the body");
    let body = &engine.scene().body;
    let [mouth_at, apex_at] =
        [mouth, apex].map(|p| path_point_anchor(body.topology(), &p).expect("a point of the body"));
    // Between which nodes of the line of the rim the mouth falls.
    let surface = body.surface();
    let at: Vec3A = mouth.position(surface.topo, surface.pos);
    let rim_line = CurveId(dart.curve);
    let derived = engine
        .scene()
        .curves
        .get(rim_line)
        .expect("the line of the rim");
    let points = derived.polyline().points;
    let far = |k: usize| {
        let (p, q) = (points[k], points[k + 1]);
        let t = ((at - p).dot(q - p) / (q - p).length_squared()).clamp(0.0, 1.0);
        (p + t * (q - p)).distance(at)
    };
    let segment = (0..points.len() - 1)
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
        .expect("a line has points");
    // The mouth is a point of that line: of the cut the piece was extracted from.
    assert!(far(segment) < 0.01, "{} mm from its line", far(segment));
    let span = mou_geodesic::span_of_segment(
        &derived.path().node_index,
        u32::try_from(segment).expect("few points"),
    );
    let mut nodes = engine
        .document()
        .lines
        .curve(rim_line)
        .expect("the line of the rim")
        .nodes
        .to_vec();

    let [mouth_node, apex_node]: [NodeId; 2] = [mouth_at, apex_at].map(|at| {
        let id = engine.new_node_id().expect("ids left");
        apply(engine, Edit::AddNode { id, at }, EditLabel::DrawLine);
        id
    });
    nodes.insert(span as usize + 1, mouth_node);
    let id = rim_line;
    apply(
        engine,
        Edit::SetCurveNodes { id, nodes },
        EditLabel::DrawLine,
    );
    let id = engine.new_curve_id().expect("ids left");
    let (kind, nodes) = (CurveKind::Geodesic, vec![mouth_node, apex_node]);
    apply(
        engine,
        Edit::AddCurve { id, kind, nodes },
        EditLabel::DrawLine,
    );
    settle(engine);
    id
}

/// What accepting one proposal came to.
#[derive(Debug, Clone, Copy)]
struct Accepted {
    dart: DartProposal,
    /// Where its mouth and its apex are on the body.
    mouth: DVec3,
    apex: DVec3,
    /// How much the piece pulls with the line drawn, in %, and how wide the mouth of the
    /// dart of that line is, mm.
    tight: f32,
    mouth_mm: f64,
    /// How far the chain of edges that was tried is from the line that was drawn, at the
    /// most, mm; and their two lengths.
    stray_mm: f64,
    chain_mm: f64,
    line_mm: f64,
}

/// The line drawn for an accepted proposal gives a mouth within this of the one of the
/// trial, mm. Measured on the darts accepted on the front of the bodice at the three sizes:
/// 0.2, 0.0 and 0.2, on mouths of 106, 100 and 147 mm. (A second dart, when the apexes are
/// let nearer, opens by 21 mm where its trial said 14: [`numbers_to_write_down`].)
const ACCEPTED_MOUTH_MM: f64 = 3.0;

/// And a piece that pulls within this of what the trial said, in points of %. Measured:
/// 0.10, 0.01 and 0.04.
const ACCEPTED_POINTS: f32 = 0.3;

/// The chain of edges of the trial is never farther than this from the line that is drawn,
/// mm: an edge of the mesh of the body. Measured: 9.8, 6.4 and 10.7.
const ACCEPTED_STRAY_MM: f64 = 15.0;

/// Asks for a dart of the front of `engine` and accepts what is proposed.
fn propose_and_accept(
    job: &mut FlattenJob,
    proposer: &mut DartProposer,
    engine: &mut Engine,
) -> Result<Accepted, DartRefusal> {
    let front = front_of(job, engine, false);
    let dart = propose(proposer, &front.input())?;
    let chain: Vec<DVec3> = proposer
        .path(dart.candidate as usize)
        .iter()
        .map(|&v| front.pos[v as usize])
        .collect();
    let (mouth, apex) = (chain[0], chain[chain.len() - 1]);
    assert_eq!(
        (
            front.pos[dart.mouth as usize],
            front.pos[dart.apex as usize]
        ),
        (mouth, apex)
    );

    let line = accept(engine, &dart);
    let derived = engine.scene().curves.get(line).expect("the dart");
    let drawn = derived.polyline().points;
    let stray_mm = chain
        .iter()
        .map(|p| {
            drawn
                .windows(2)
                .map(|w| {
                    let (a, b) = (w[0].as_dvec3(), w[1].as_dvec3());
                    let t = ((*p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                    (a + t * (b - a)).distance(*p)
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max);
    let line_mm = derived.length_mm();
    let after = front_of(job, engine, false);
    // The dart of the line: the one whose mouth is where the proposal put it.
    let (_, _, mouth_mm) = after
        .darts()
        .into_iter()
        .min_by(|a, b| a.0.distance(mouth).total_cmp(&b.0.distance(mouth)))
        .expect("the piece has the dart");
    Ok(Accepted {
        dart,
        mouth,
        apex,
        tight: after.tight(),
        mouth_mm,
        stray_mm,
        chain_mm: chain.windows(2).map(|w| w[0].distance(w[1])).sum(),
        line_mm,
    })
}

/// What holds for every proposal that is accepted: it was worth proposing, and the line
/// that is drawn is the dart that was tried.
fn check_accepted(what: &str, before: f32, accepted: &Accepted) {
    let Accepted {
        dart,
        tight,
        mouth_mm,
        stray_mm,
        ..
    } = *accepted;
    assert!(
        (100.0 * dart.tight_before - before).abs() < 1e-3,
        "{what}: {dart:?}"
    );
    assert!(f64::from(dart.tight_before) > TIGHT_NOTE, "{what}");
    assert!(
        dart.tight <= (1.0 - MIN_RELIEF) * dart.tight_before && dart.mouth_mm >= MIN_MOUTH_MM,
        "{what}: {dart:?}"
    );
    assert!(
        (mouth_mm - dart.mouth_mm).abs() <= ACCEPTED_MOUTH_MM,
        "{what}: a mouth of {mouth_mm} mm for {} tried",
        dart.mouth_mm
    );
    assert!(
        (tight - 100.0 * dart.tight).abs() <= ACCEPTED_POINTS,
        "{what}: pulls by {tight}% for {} tried",
        100.0 * dart.tight
    );
    assert!(stray_mm <= ACCEPTED_STRAY_MM, "{what}: {stray_mm} mm");
}

/// How much the front of the bodice pulls with its two darts drawn by hand, on the form, in
/// %, at the sizes 38, 44, 54 (`flatten_golden.rs`, `MEASURED`).
const BY_HAND: [f32; 3] = [9.36, 6.74, 7.17];

/// The numbers here hold to this, in points of %, from one machine to another
/// (`flatten_golden.rs`, `MEASURED_TOL`).
const MEASURED_TOL: f32 = 0.1;

/// A dart asked for twice, and accepted when one is proposed, may leave the front pulling
/// by this much more than the darts drawn by hand, in points of %: the criterion of the plan
/// (`docs/plans/M3.md`, 2.7).
const COUNTER_POINTS: f32 = 1.5;

/// What asking twice comes to on the front without darts, at the sizes 38, 44, 54: how much
/// the front pulls after the first proposal is accepted, in %, and why the second request is
/// turned down.
///
/// **One dart is proposed, not two.** It takes the front from 18–21% to 8.0–10.4%, where the
/// two darts drawn by hand leave 6.7–9.4%: 1.03, 1.26 and 1.60 points more. What is left is
/// what a dart leaves beyond its tip, and it is there that the piece still pulls, around
/// the apex: the plan keeps two apexes [`APEX_APART_MM`] apart, so nothing can be tried
/// ([`DartRefusal::Darted`]). The two darts drawn by hand end 14, 15 and 19 mm from
/// each other.
///
/// With two apexes allowed 20 mm apart ([`numbers_to_write_down`]) a second dart is proposed
/// at 38 only, and takes the front to 6.99%; at 44 the best second dart takes away just
/// under the quarter a proposal must take, and at 54 (with the apexes free) 23.6%. So the
/// first dart does too much of the work for a second one to be worth proposing, and too
/// little to stand in for two.
const ASKED_TWICE: [(f32, Refused); 3] = [
    (10.39, Refused::Darted),
    (8.00, Refused::Darted),
    (8.77, Refused::Darted),
];

/// Whether the front is within [`COUNTER_POINTS`] of the one with its darts drawn by hand,
/// at the sizes 38, 44, 54: **not at 54**, by a tenth of a point. The check of the plan is
/// not passed. (The numbers move by half a point with choices that have no better or worse:
/// with the middle of what pulls taken under the surface instead of on it, 9.92, 7.16 and
/// 7.69, all within; with chains that are the plain shortest way, 10.39, 7.16 and 8.75.)
const WITHIN: [bool; 3] = [true, true, false];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    Darted,
    NotEnough,
}

/// The check of the plan: the front of the bodice without its darts, a dart asked for twice
/// and accepted when one is proposed, against the front with its darts drawn by hand. See
/// [`ASKED_TWICE`] and [`WITHIN`].
#[test]
fn proposed_darts_against_those_drawn_by_hand() {
    let mut job = FlattenJob::new();
    let mut proposer = DartProposer::new();
    for (k, size) in CHECK_SIZES.into_iter().enumerate() {
        let hand = front_of(
            &mut job,
            &garment_without(Garment::Bodice, &[], size),
            false,
        );
        assert!((hand.tight() - BY_HAND[k]).abs() < MEASURED_TOL, "{size}");

        let mut engine = garment_without(Garment::Bodice, &FRONT_DARTS, size);
        let mut tight = front_of(&mut job, &engine, false).tight();
        let mut accepted = 0;
        let mut refused = None;
        for request in 1..=2 {
            let what = format!("size {size}, request {request}");
            match propose_and_accept(&mut job, &mut proposer, &mut engine) {
                Ok(dart) => {
                    check_accepted(&what, tight, &dart);
                    println!(
                        "{what}: from {tight:.2}% to {:.2}% ({:.2} tried), mouth {:.1} mm \
                         ({:.1} tried) at {:.0?}, apex at {:.0?}; chain {:.0} mm, {:.1} from the \
                         line of {:.0} mm",
                        dart.tight,
                        100.0 * dart.dart.tight,
                        dart.mouth_mm,
                        dart.dart.mouth_mm,
                        dart.mouth,
                        dart.apex,
                        dart.chain_mm,
                        dart.stray_mm,
                        dart.line_mm
                    );
                    tight = dart.tight;
                    accepted += 1;
                }
                Err(refusal) => {
                    println!("{what}: {refusal:?}");
                    refused = Some(match refusal {
                        DartRefusal::Darted => Refused::Darted,
                        DartRefusal::NotEnough { .. } => Refused::NotEnough,
                        other => panic!("{what}: {other:?}"),
                    });
                    break;
                }
            }
        }
        let front = front_of(&mut job, &engine, false);
        println!(
            "size {size}: {accepted} accepted, {:.2}% at the end; {:.2}% by hand, {:+.2}",
            front.tight(),
            BY_HAND[k],
            front.tight() - BY_HAND[k]
        );
        assert!(!front.stops_the_print(), "{size}: {:?}", front.flat.issue);
        // What a dart is for: the warning is gone, a note is left.
        assert!(f64::from(front.flat.tight) < TIGHT_LIMIT, "{size}");
        // What is written down.
        let (written, why) = ASKED_TWICE[k];
        assert!(
            (front.tight() - written).abs() < MEASURED_TOL,
            "{size}: {}",
            front.tight()
        );
        assert_eq!((accepted, refused), (1, Some(why)), "{size}");
        // The criterion, as it stands.
        assert_eq!(
            front.tight() <= BY_HAND[k] + COUNTER_POINTS,
            WITHIN[k],
            "{size}: {}% for {}% by hand",
            front.tight(),
            BY_HAND[k]
        );
    }
}

/// The sizes of the table, 38 to 54.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// Risk R4 of the plan: a dart accepted at one size is two points of the body and follows
/// the sizes; at another size the piece may overlap. Counted here: the dart proposed at
/// each of the three sizes of the checks, taken to the nine sizes of the table. None of the
/// 27 fronts stops the print, and none pulls beyond the limit of the warning.
#[test]
fn an_accepted_dart_at_the_nine_sizes() {
    let mut job = FlattenJob::new();
    let mut proposer = DartProposer::new();
    let mut stopped = Vec::new();
    for from in CHECK_SIZES {
        let mut engine = garment_without(Garment::Bodice, &FRONT_DARTS, from);
        let dart = propose_and_accept(&mut job, &mut proposer, &mut engine).expect("a dart");
        for (gesture, size) in (60..).zip(ALL_SIZES) {
            apply_size(&mut engine, size, gesture);
            settle(&mut engine);
            let front = front_of(&mut job, &engine, false);
            let (_, _, mouth_mm) = front.darts()[0];
            println!(
                "accepted at {from} ({:.2}%), at {size}: {:.2}%, mouth {mouth_mm:.1} mm, {:?}",
                dart.tight,
                front.tight(),
                front.flat.issue
            );
            assert_eq!(front.darts().len(), 1, "{from} at {size}");
            if front.stops_the_print() {
                stopped.push((from, size, front.flat.issue));
            }
            assert!(
                f64::from(front.flat.tight) < TIGHT_LIMIT,
                "{from} at {size}: {}",
                front.tight()
            );
        }
    }
    assert!(stopped.is_empty(), "{stopped:?}");
}

/// Everything a search leaves behind, as bits.
fn bits(proposer: &DartProposer) -> Vec<u64> {
    let of = |c: &DartCandidate| {
        [
            u64::from(c.mouth),
            u64::from(c.apex),
            u64::from(c.arc),
            c.length_mm.to_bits(),
            c.stage as u64,
            u64::from(c.tight.to_bits()),
            c.mouth_mm.to_bits(),
            u64::from(c.excluded.is_some()),
        ]
    };
    let best = proposer.best().map_or([u64::MAX; 4], |dart| {
        [
            u64::from(dart.candidate),
            u64::from(dart.tight.to_bits()),
            dart.mouth_mm.to_bits(),
            dart.length_mm.to_bits(),
        ]
    });
    proposer
        .candidates()
        .iter()
        .flat_map(of)
        .chain(best)
        .collect()
}

/// The same proposal, to the bit, however the units of work are split among the calls, from
/// a proposer that is new and from one that has just proposed for another piece; and what
/// holds for every candidate.
#[test]
fn the_same_proposal_however_the_work_is_split() {
    let mut job = FlattenJob::new();
    let engine = garment_without(Garment::Bodice, &FRONT_DARTS, GOLDEN_SIZE);
    let front = front_of(&mut job, &engine, false);
    let other = front_of(
        &mut job,
        &garment_without(Garment::Bodice, &FRONT_DARTS, 38),
        false,
    );

    let mut proposer = DartProposer::new();
    let whole = propose(&mut proposer, &front.input()).expect("a dart");
    let expected = bits(&proposer);
    let expected_refusal = proposer.refusal();
    let paths: Vec<Vec<u32>> = (0..proposer.candidates().len())
        .map(|c| proposer.path(c).to_vec())
        .collect();

    // What holds for every candidate.
    let candidates = proposer.candidates();
    assert!(candidates.len() >= 8 && candidates.len() <= MAX_CANDIDATES);
    let topo = &front.mesh.topo;
    for (c, path) in candidates.iter().zip(&paths) {
        assert_eq!((path[0], path[path.len() - 1]), (c.mouth, c.apex));
        // Not from the centre, not from a lip, clear of the corners.
        let arc = &front.mesh.rim_arcs[c.arc as usize];
        assert!(!front.centre.contains(&c.arc) && arc.kind != RimKind::Dart);
        let on_arc: Vec<u32> = front.mesh.arc_vertices(c.arc as usize).collect();
        let at = on_arc
            .iter()
            .position(|&v| v == c.mouth)
            .expect("on its arc");
        let run = |vertices: &[u32]| -> f64 {
            vertices
                .windows(2)
                .map(|w| front.pos[w[0] as usize].distance(front.pos[w[1] as usize]))
                .sum()
        };
        assert!(run(&on_arc[..=at]) >= MOUTH_CLEAR_MM && run(&on_arc[at..]) >= MOUTH_CLEAR_MM);
        // A chain of edges that touches the rim at its mouth only.
        let boundary = |v: u32| topo.is_boundary_vertex(mou_mesh::VertexId(v));
        assert!(boundary(path[0]) && path[1..].iter().all(|&v| !boundary(v)));
        assert!((run(path) - c.length_mm).abs() < 1e-9);
        assert_ne!(c.stage, DartStage::Waiting);
    }
    // Two were taken all the way, on two stretches of the rim, and the best of them is
    // what is proposed.
    let settled: Vec<&DartCandidate> = candidates
        .iter()
        .filter(|c| c.stage == DartStage::Pattern)
        .collect();
    assert_eq!(settled.len(), 2);
    assert_ne!(settled[0].arc, settled[1].arc);
    assert!(settled.iter().all(|c| c.excluded.is_none()));
    assert!(settled.iter().all(|c| whole.tight <= c.tight));
    let chosen = &candidates[whole.candidate as usize];
    assert_eq!(
        (chosen.mouth, chosen.apex, chosen.tight, chosen.mouth_mm),
        (whole.mouth, whole.apex, whole.tight, whole.mouth_mm)
    );
    assert_eq!(
        whole.curve, front.mesh.rim_arcs[whole.arc as usize].curve,
        "the line of the rim"
    );

    // The apex is about the clearance from the middle of what pulls: the same for all, to
    // an edge of the mesh.
    let apexes: Vec<DVec3> = candidates
        .iter()
        .map(|c| front.pos[c.apex as usize])
        .collect();
    let count = u32::try_from(apexes.len()).expect("few candidates");
    let middle = apexes.iter().sum::<DVec3>() / f64::from(count);
    for apex in &apexes {
        let away = apex.distance(middle);
        assert!(away < 2.0 * APEX_CLEARANCE_MM, "{away}");
    }
    const { assert!(APEX_NEAREST_MM < APEX_CLEARANCE_MM) };

    for steps in [1, 3, 17, 100, 1000] {
        let mut split = DartProposer::new();
        // After another piece.
        assert!(propose(&mut split, &other.input()).is_ok());
        assert_eq!(split.start(&front.input()), Ok(()));
        let mut calls = 0;
        while !split.advance(steps) {
            calls += 1;
            assert!(split.best().is_none() && split.refusal().is_none());
        }
        assert!(steps > 100 || calls > 10, "{steps}: {calls} calls");
        assert_eq!(bits(&split), expected, "{steps} at a time");
        assert_eq!(split.refusal(), expected_refusal);
        assert_eq!(split.best(), Some(&whole), "{steps} at a time");
        for (c, path) in paths.iter().enumerate() {
            assert_eq!(split.path(c), path.as_slice());
        }
        // Done: nothing more happens.
        assert!(split.advance(steps));
        assert_eq!(bits(&split), expected);
    }
}

/// How much the front of the reference skirt pulls at size 44, in %
/// (`flatten_golden.rs`, `MEASURED`): under the 4% of the note.
const SKIRT_FRONT: f32 = 2.06;

/// When nothing is proposed, and why: a piece that does not pull; a piece with an edge
/// opened; a piece with every stretch of its rim barred; a piece whose darts already end
/// where it pulls.
#[test]
fn what_is_not_proposed() {
    let mut job = FlattenJob::new();
    let mut proposer = DartProposer::new();

    // The front of the skirt pulls by 2%: under the note, no proposal.
    let skirt = front_of(
        &mut job,
        &garment_without(Garment::Skirt, &[], GOLDEN_SIZE),
        false,
    );
    assert!((skirt.tight() - SKIRT_FRONT).abs() < MEASURED_TOL);
    assert!(f64::from(skirt.flat.tight) < TIGHT_NOTE);
    assert_eq!(
        propose(&mut proposer, &skirt.input()),
        Err(DartRefusal::NotTight {
            tight: skirt.flat.tight
        })
    );
    assert_eq!(proposer.candidates().len(), 0);

    let engine = garment_without(Garment::Bodice, &FRONT_DARTS, GOLDEN_SIZE);
    let front = front_of(&mut job, &engine, false);
    // Opened: nothing, whatever else.
    let opened = DartInput {
        opened: true,
        ..front.input()
    };
    assert_eq!(propose(&mut proposer, &opened), Err(DartRefusal::Opened));
    // Every stretch barred: no mouth.
    let all: Vec<u32> = (0u32..).zip(&front.mesh.rim_arcs).map(|(i, _)| i).collect();
    let barred = DartInput {
        barred: &all,
        ..front.input()
    };
    assert_eq!(propose(&mut proposer, &barred), Err(DartRefusal::NoMouth));
    // A stretch that is not there, a pattern of another piece.
    let wrong = DartInput {
        barred: &[99],
        ..front.input()
    };
    assert_eq!(propose(&mut proposer, &wrong), Err(DartRefusal::Mismatch));
    let wrong = DartInput {
        flat: &skirt.flat,
        ..front.input()
    };
    assert_eq!(propose(&mut proposer, &wrong), Err(DartRefusal::Mismatch));

    // With the centre front free, the best dart starts from it (the fabric to take out is
    // nearest there): barring it is what keeps a dart off the fold.
    let free = DartInput {
        barred: &[],
        ..front.input()
    };
    let from_centre = propose(&mut proposer, &free).expect("a dart");
    assert!(front.centre.contains(&from_centre.arc), "{from_centre:?}");
    let barred = propose(&mut proposer, &front.input()).expect("a dart");
    assert!(!front.centre.contains(&barred.arc));

    // The bodice with its darts drawn by hand pulls by 6.7%, over the note: where it pulls
    // its two darts end, and no third is proposed.
    let hand = front_of(
        &mut job,
        &garment_without(Garment::Bodice, &[], GOLDEN_SIZE),
        false,
    );
    assert!(f64::from(hand.flat.tight) > TIGHT_NOTE);
    assert_eq!(
        propose(&mut proposer, &hand.input()),
        Err(DartRefusal::Darted)
    );
    // And no candidate ever starts from a lip: with the apexes free to be anywhere.
    proposer.set_apex_apart(Some(0.0));
    let _ = propose(&mut proposer, &hand.input());
    assert_ne!(proposer.candidates().len(), 0);
    for c in proposer.candidates() {
        assert_ne!(hand.mesh.rim_arcs[c.arc as usize].kind, RimKind::Dart);
        assert!(!hand.centre.contains(&c.arc));
    }
    proposer.set_apex_apart(None);
}

/// A piece on the fold: the trials keep its centre straight, as its pattern does, and no
/// dart starts from it. The front of the bodice without darts, with its centre front held
/// on a line.
#[test]
fn a_piece_on_the_fold_keeps_its_fold() {
    let mut job = FlattenJob::new();
    let mut proposer = DartProposer::new();
    let engine = garment_without(Garment::Bodice, &FRONT_DARTS, GOLDEN_SIZE);
    let front = front_of(&mut job, &engine, true);
    let free = front_of(&mut job, &engine, false);
    // Straightening the centre costs the piece something.
    assert!(front.flat.tight > free.flat.tight);
    let input = DartInput {
        straight: &front.centre,
        barred: &[],
        ..front.input()
    };
    let dart = propose(&mut proposer, &input).expect("a dart");
    println!(
        "on the fold: from {:.2}% to {:.2}%, mouth {:.1} mm",
        front.tight(),
        100.0 * dart.tight,
        dart.mouth_mm
    );
    assert!(
        proposer
            .candidates()
            .iter()
            .all(|c| !front.centre.contains(&c.arc))
    );
    assert!(proposer.candidates().iter().all(|c| !matches!(
        c.excluded,
        Some(DartExclusion::Slit(_) | DartExclusion::Flatten(_))
    )));

    // The trial of the proposal, made here again: the pattern of the slit piece with the
    // same stretches straight has the numbers of the proposal, and its fold is a line.
    let path = proposer.path(dart.candidate as usize);
    let mut ws = mou_pattern::darts::SlitWorkspace::new();
    let mut opened = PieceMesh::new();
    let found = mou_pattern::darts::slit(&front.mesh, path, &mut ws, &mut opened).expect("a slit");
    let mut pos = Vec::new();
    ws.carry(&front.pos, &mut pos);
    let straight: Vec<u32> = (0u32..)
        .zip(ws.arc_origin())
        .filter(|(_, origin)| front.centre.contains(origin))
        .map(|(arc, _)| arc)
        .collect();
    assert_eq!(straight.len(), front.centre.len());
    let shape = FlatShape {
        straight: &straight,
    };
    assert_eq!(job.start_shaped(&opened, &pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    let flat = job.flat();
    assert_eq!(flat.tight, dart.tight);
    let mouth = flat
        .darts
        .iter()
        .find(|d| d.arc == found.lips[0])
        .expect("the dart");
    assert_eq!(mouth.mouth_mm, dart.mouth_mm);
    assert!(job.stats().straight > 0);
    // The fold is a vertical line.
    let x =
        flat.uv[opened.rim[opened.rim_arcs[straight[0] as usize].rim.start as usize] as usize].x;
    for &arc in &straight {
        for v in opened.arc_vertices(arc as usize) {
            assert!(
                (flat.uv[v as usize].x - x).abs() < 1e-9,
                "the fold is a line"
            );
        }
    }
}

/// The numbers of the report of M3-T38, to read: what is proposed at each size, round after
/// round, with the rules of the plan and with two apexes allowed as near as the two darts
/// drawn by hand are.
#[test]
#[ignore = "prints the numbers of the report"]
fn numbers_to_write_down() {
    let mut job = FlattenJob::new();
    let mut proposer = DartProposer::new();
    for apart in [APEX_APART_MM, 20.0] {
        proposer.set_apex_apart(Some(apart));
        for (size, by_hand) in CHECK_SIZES.into_iter().zip(BY_HAND) {
            let hand = front_of(
                &mut job,
                &garment_without(Garment::Bodice, &[], size),
                false,
            );
            println!(
                "== apexes {apart} mm apart, size {size}: by hand {:.2}%, darts {:.0?}",
                hand.tight(),
                hand.darts()
            );
            let mut engine = garment_without(Garment::Bodice, &FRONT_DARTS, size);
            for round in 1..=3 {
                let front = front_of(&mut job, &engine, false);
                let clock = std::time::Instant::now();
                let found = propose(&mut proposer, &front.input());
                let took = clock.elapsed();
                println!(
                    "  round {round}: {:.2}%; {} candidates in {:.1} ms: {found:.3?}",
                    front.tight(),
                    proposer.candidates().len(),
                    1e3 * took.as_secs_f64()
                );
                for c in proposer.candidates() {
                    println!(
                        "      arc {} mouth {:.0?} apex {:.0?} {:.0} mm: {:?} {:.2}% mouth \
                         {:.1} {:?}",
                        c.arc,
                        front.pos[c.mouth as usize],
                        front.pos[c.apex as usize],
                        c.length_mm,
                        c.stage,
                        100.0 * c.tight,
                        c.mouth_mm,
                        c.excluded
                    );
                }
                match propose_and_accept(&mut job, &mut proposer, &mut engine) {
                    Ok(dart) => println!(
                        "    accepted: {:.2}% ({:.2} tried), mouth {:.1} ({:.1} tried), chain \
                         {:.0} mm {:.1} from the line of {:.0} mm",
                        dart.tight,
                        100.0 * dart.dart.tight,
                        dart.mouth_mm,
                        dart.dart.mouth_mm,
                        dart.chain_mm,
                        dart.stray_mm,
                        dart.line_mm
                    ),
                    Err(_) => break,
                }
            }
            let front = front_of(&mut job, &engine, false);
            println!(
                "  at the end: {:.2}% with {} darts {:.0?}; by hand {by_hand}, limit {:.2}; \
                 stops the print: {}",
                front.tight(),
                front.darts().len(),
                front.darts(),
                by_hand + COUNTER_POINTS,
                front.stops_the_print()
            );
        }
    }
}
