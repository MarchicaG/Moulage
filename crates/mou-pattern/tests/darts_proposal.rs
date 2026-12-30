//! The proposal of a dart (M3-T38) on pieces made by hand, where the answer
//! is known.
//!
//! - **A cone with its tip** is flat everywhere but at the tip, where it is
//!   short of a wedge: the dart that is proposed runs from the rim to the
//!   clearance from the tip, opens by that wedge and leaves the piece
//!   pulling only around its tip.
//! - **A flat piece**, a piece with fabric to spare and none short, a piece
//!   that is opened: nothing is proposed, and the refusal says which.
//! - **A saddle** pulls, but no dart helps it: its lips would cross.
//! - **Every candidate** of any piece is a chain of edges from a vertex of
//!   the rim that may be a mouth to a vertex inside, which slits into a
//!   piece with the invariants of the half-edge structure; what is proposed
//!   passes the two thresholds; and the proposal is the same bytes however
//!   the work is split, from a new proposer as from one that has seen
//!   another piece (properties).
//!
//! The reference garments are in `darts_golden.rs` of `mou-core`.

// Exact comparisons are the point of the determinism tests.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

mod flatten_common;

use std::f64::consts::TAU;

use flatten_common::{Sample, grid, noise, polar, with_arcs};
use glam::DVec3;
use mou_mesh::VertexId;
use mou_pattern::darts::{
    APEX_CLEARANCE_MM, APEX_NEAREST_MM, DartCandidate, DartExclusion, DartInput, DartProposal,
    DartProposer, DartRefusal, DartStage, MAX_CANDIDATES, MIN_MOUTH_MM, MIN_RELIEF, MOUTH_CLEAR_MM,
    MOUTH_SPACING_MM, SlitWorkspace, slit,
};
use mou_pattern::flatten::checks::TIGHT_NOTE;
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::piece::{PieceMesh, RimKind};
use proptest::prelude::*;

/// A piece made by hand, flattened.
struct Piece {
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    flat: FlatPiece,
}

impl Piece {
    /// The piece of `sample`, its rim divided in `stretches` stretches of
    /// about the same number of edges, flattened all the way.
    fn new(sample: &Sample, stretches: usize) -> Self {
        let mesh = sample.mesh();
        let step = (mesh.rim.len() / stretches.max(1)).max(1);
        let corners: Vec<DVec3> = mesh
            .rim
            .iter()
            .step_by(step)
            .take(stretches)
            .map(|&v| sample.pos[v as usize])
            .collect();
        let mesh = with_arcs(mesh, &sample.pos, &corners);
        let mut job = FlattenJob::new();
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        assert!(job.advance(u32::MAX));
        Self {
            mesh,
            pos: sample.pos.clone(),
            flat: job.flat().clone(),
        }
    }

    fn input(&self) -> DartInput<'_> {
        DartInput {
            mesh: &self.mesh,
            pos: &self.pos,
            flat: &self.flat,
            straight: &[],
            barred: &[],
            opened: false,
        }
    }
}

/// A cone with its tip, seen from outside: half-angle `half` at the tip,
/// `rings` rings `step` mm apart along the rulings, `sectors` flat sides,
/// each vertex moved along its ruling by up to `wobble` of a step.
fn cone(seed: u64, rings: u32, sectors: u32, half: f64, step: f64, wobble: f64) -> Sample {
    polar(rings, sectors, true, 0, |r, s| {
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        let along = step * (r + wobble * noise(seed, r, s % f64::from(sectors)));
        let along = if r == 0.0 { 0.0 } else { along };
        along
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    })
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

/// What holds for the candidates of any search on `piece`, and for what it
/// ends in.
fn check(piece: &Piece, input: &DartInput<'_>, proposer: &DartProposer) {
    let (mesh, pos) = (&piece.mesh, &piece.pos);
    let topo = &mesh.topo;
    let run = |vertices: &[u32]| -> f64 {
        vertices
            .windows(2)
            .map(|w| pos[w[0] as usize].distance(pos[w[1] as usize]))
            .sum()
    };
    let candidates = proposer.candidates();
    assert!(candidates.len() <= MAX_CANDIDATES);
    let (mut ws, mut opened) = (SlitWorkspace::new(), PieceMesh::new());
    for (i, c) in candidates.iter().enumerate() {
        let path = proposer.path(i);
        assert!(path.len() >= 2);
        assert_eq!((path[0], path[path.len() - 1]), (c.mouth, c.apex));
        assert!((run(path) - c.length_mm).abs() < 1e-9, "{c:?}");
        // The mouth: on a stretch that may have one, clear of its ends.
        let arc = &mesh.rim_arcs[c.arc as usize];
        assert_ne!(arc.kind, RimKind::Dart, "{c:?}");
        assert!(!input.barred.contains(&c.arc) && !input.straight.contains(&c.arc));
        let on_arc: Vec<u32> = mesh.arc_vertices(c.arc as usize).collect();
        let at = on_arc
            .iter()
            .position(|&v| v == c.mouth)
            .expect("on its arc");
        assert!(run(&on_arc[..=at]) >= MOUTH_CLEAR_MM && run(&on_arc[at..]) >= MOUTH_CLEAR_MM);
        // The chain: edges of the piece, on the rim at the mouth only; it
        // slits, into a piece that is a mesh.
        let boundary = |v: u32| topo.is_boundary_vertex(VertexId(v));
        assert!(boundary(path[0]) && path[1..].iter().all(|&v| !boundary(v)));
        let found = slit(mesh, path, &mut ws, &mut opened);
        if let Some(DartExclusion::Slit(error)) = c.excluded {
            assert_eq!(found, Err(error));
        } else {
            assert!(found.is_ok(), "{found:?}");
            assert_eq!(opened.topo.check_invariants(), Ok(()));
            assert_eq!(opened.rim.len(), mesh.rim.len() + 2 * (path.len() - 1));
        }
        // What it says of itself.
        match c.stage {
            DartStage::Waiting => assert!(c.excluded.is_some() || !proposer.is_done()),
            DartStage::Preview | DartStage::Pattern => {
                assert!(c.tight >= 0.0 && c.mouth_mm >= 0.0, "{c:?}");
            }
        }
    }
    // Two mouths on one stretch are apart.
    for (i, a) in candidates.iter().enumerate() {
        for b in &candidates[..i] {
            if a.arc == b.arc {
                let on_arc: Vec<u32> = mesh.arc_vertices(a.arc as usize).collect();
                let place = |v: u32| on_arc.iter().position(|&w| w == v).expect("on its arc");
                let (from, to) = (
                    place(a.mouth).min(place(b.mouth)),
                    place(a.mouth).max(place(b.mouth)),
                );
                assert!(run(&on_arc[from..=to]) >= MOUTH_SPACING_MM - 1e-9);
            }
        }
    }
    if !proposer.is_done() {
        assert!(proposer.best().is_none() && proposer.refusal().is_none());
        return;
    }
    match (proposer.best(), proposer.refusal()) {
        (Some(dart), None) => {
            let c = &candidates[dart.candidate as usize];
            assert_eq!((c.stage, c.excluded), (DartStage::Pattern, None));
            assert_eq!((c.mouth, c.apex, c.arc), (dart.mouth, dart.apex, dart.arc));
            assert_eq!(
                (c.tight, c.mouth_mm, c.length_mm),
                (dart.tight, dart.mouth_mm, dart.length_mm)
            );
            assert_eq!(dart.tight_before, input.flat.tight);
            assert_eq!(dart.curve, mesh.rim_arcs[dart.arc as usize].curve);
            // Worth proposing.
            assert!(f64::from(dart.tight_before) > TIGHT_NOTE);
            assert!(
                dart.tight <= (1.0 - MIN_RELIEF) * dart.tight_before,
                "{dart:?}"
            );
            assert!(dart.mouth_mm >= MIN_MOUTH_MM, "{dart:?}");
            // A piece made by hand has no body.
            assert_eq!(dart.on_body.is_some(), !mesh.points.is_empty());
        }
        (None, Some(refusal)) => match refusal {
            DartRefusal::NotTight { tight } => {
                assert_eq!(candidates.len(), 0);
                assert_eq!(tight, input.flat.tight);
            }
            DartRefusal::NotEnough { .. } => assert_ne!(candidates.len(), 0),
            _ => assert_eq!(candidates.len(), 0, "{refusal:?}"),
        },
        other => panic!("a proposal or a refusal: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Known cases
// ---------------------------------------------------------------------------

/// Half-angle at the tip, rings, sectors of the cones of the known cases.
const CONES: [(f64, u32, u32); 3] = [(1.0, 12, 24), (0.8, 12, 24), (1.2, 14, 20)];

/// A cone with its tip is a flat sheet with a wedge missing: `2π (1 − sin
/// α)` for a half-angle `α` at the tip. Whole, it pulls around the tip. The
/// dart that is proposed runs along a ruling from the rim to the clearance
/// from the tip, opens by that wedge (a mouth of twice the length of the
/// dart times the sine of half the wedge, less what the tip left closed
/// holds back), and leaves the piece pulling a quarter as much at the most.
#[test]
fn a_cone_gets_the_dart_that_opens_it() {
    let mut proposer = DartProposer::new();
    for (half, rings, sectors) in CONES {
        let step = 10.0;
        let piece = Piece::new(&cone(1, rings, sectors, half, step, 0.0), 4);
        let wedge = TAU * (1.0 - half.sin());
        let before = piece.flat.tight;
        assert!(f64::from(before) > TIGHT_NOTE, "{half}: {before}");
        let dart = propose(&mut proposer, &piece.input()).expect("a dart");
        check(&piece, &piece.input(), &proposer);
        println!(
            "cone {half}: a wedge of {:.1}°, pulls by {:.2}%; with the dart {:.2}%, mouth {:.1} mm, \
             {:.0} mm long, {} candidates",
            wedge.to_degrees(),
            100.0 * before,
            100.0 * dart.tight,
            dart.mouth_mm,
            dart.length_mm,
            proposer.candidates().len()
        );
        // The apex: on the first or the second ring, the clearance from the
        // tip to within a ring; the mouth on the rim, a ruling away.
        let tip = piece.pos[0];
        let from_tip = piece.pos[dart.apex as usize].distance(tip);
        assert!(
            (APEX_NEAREST_MM..=APEX_CLEARANCE_MM + step).contains(&from_tip),
            "{half}: {from_tip}"
        );
        let slant = step * f64::from(rings);
        assert!((piece.pos[dart.mouth as usize].distance(tip) - slant).abs() < 1e-9);
        // Along a ruling, or nearly: no longer than the slant.
        assert!(dart.length_mm <= slant - from_tip + step, "{dart:?}");
        // It takes nearly all away.
        assert!(
            dart.tight <= 0.3 * before,
            "{half}: {} of {before}",
            dart.tight
        );
        // The mouth: the wedge at the rim, about the apex.
        let chord = 2.0 * (slant - from_tip) * (0.5 * wedge).sin();
        assert!(
            (0.75 * chord..=1.05 * chord).contains(&dart.mouth_mm),
            "{half}: a mouth of {} for a chord of {chord}",
            dart.mouth_mm
        );
    }
}

/// A sheet in a plane, and one that is a tenth of a tube: nothing pulls,
/// nothing is proposed.
#[test]
fn a_flat_piece_gets_none() {
    let mut proposer = DartProposer::new();
    let flat = grid(
        12,
        12,
        |_, _| false,
        |i, j| DVec3::new(10.0 * i, 10.0 * j, 0.0),
    );
    let rolled = grid(
        12,
        12,
        |_, _| false,
        |i, j| {
            let a = 0.05 * i;
            DVec3::new(200.0 * a.sin(), 10.0 * j, 200.0 * a.cos())
        },
    );
    for sample in [flat, rolled] {
        let piece = Piece::new(&sample, 4);
        assert!(piece.flat.tight < 1e-3, "{}", piece.flat.tight);
        assert_eq!(
            propose(&mut proposer, &piece.input()),
            Err(DartRefusal::NotTight {
                tight: piece.flat.tight
            })
        );
        check(&piece, &piece.input(), &proposer);
        // Done: nothing happens.
        assert!(proposer.advance(100) && proposer.best().is_none());
    }
}

/// A saddle `z = h (x² − y²) / r²`, 160 mm across.
fn saddle(height: f64) -> Sample {
    grid(
        16,
        16,
        |_, _| false,
        |i, j| {
            let (x, y) = (10.0 * i - 80.0, 10.0 * j - 80.0);
            DVec3::new(x, y, height * (x * x - y * y) / 6400.0)
        },
    )
}

/// A saddle has fabric to spare all round and is short across: it pulls,
/// by 12%, but there is nothing to take out. Every dart tried stays closed
/// (its lips would cross) and none is proposed: the refusal says that a
/// dart is not enough.
#[test]
fn a_saddle_gets_none() {
    let mut proposer = DartProposer::new();
    let piece = Piece::new(&saddle(40.0), 4);
    assert!(f64::from(piece.flat.tight) > 2.0 * TIGHT_NOTE);
    assert!(piece.flat.loose > piece.flat.tight);
    let refusal = propose(&mut proposer, &piece.input()).expect_err("no dart");
    check(&piece, &piece.input(), &proposer);
    let DartRefusal::NotEnough { tight, mouth_mm } = refusal else {
        panic!("{refusal:?}");
    };
    println!(
        "saddle: pulls by {:.2}%, the best dart leaves {:.2}% with a mouth of {mouth_mm:.2} mm",
        100.0 * piece.flat.tight,
        100.0 * tight
    );
    assert!(mouth_mm < MIN_MOUTH_MM);
    let tried = proposer
        .candidates()
        .iter()
        .filter(|c| c.stage != DartStage::Waiting);
    assert!(tried.clone().count() >= 4);
    for c in tried {
        assert!(c.excluded.is_some() || c.mouth_mm < MIN_MOUTH_MM, "{c:?}");
    }
    // A shallow one does not pull enough to ask.
    let shallow = Piece::new(&saddle(20.0), 4);
    assert!(f64::from(shallow.flat.tight) < TIGHT_NOTE);
    assert!(matches!(
        propose(&mut proposer, &shallow.input()),
        Err(DartRefusal::NotTight { .. })
    ));
}

/// What is refused before anything is tried, and the degenerate pieces.
#[test]
fn what_is_refused_at_the_start() {
    let mut proposer = DartProposer::new();
    let (half, rings, sectors) = CONES[0];
    let sample = cone(1, rings, sectors, half, 10.0, 0.0);
    let piece = Piece::new(&sample, 4);
    let input = piece.input();
    let refused = |proposer: &mut DartProposer, input: &DartInput<'_>| {
        let refusal = propose(proposer, input).expect_err("refused");
        assert!(proposer.candidates().is_empty() && proposer.path(0).is_empty());
        refusal
    };

    // Opened.
    let opened = DartInput {
        opened: true,
        ..input
    };
    assert_eq!(refused(&mut proposer, &opened), DartRefusal::Opened);
    // Every stretch barred, or kept straight; a stretch that is not there.
    let all = [0, 1, 2, 3];
    let barred = DartInput {
        barred: &all,
        ..input
    };
    assert_eq!(refused(&mut proposer, &barred), DartRefusal::NoMouth);
    let wrong = DartInput {
        barred: &[4],
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    let wrong = DartInput {
        straight: &[9],
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    // Positions and pattern of another piece, or not numbers.
    let wrong = DartInput {
        pos: &piece.pos[1..],
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    let other = Piece::new(&cone(1, rings + 1, sectors, half, 10.0, 0.0), 4);
    let wrong = DartInput {
        flat: &other.flat,
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    let mut nan = piece.pos.clone();
    nan[7].y = f64::NAN;
    let wrong = DartInput { pos: &nan, ..input };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    let unfinished = FlatPiece {
        sigma: Vec::new(),
        ..piece.flat.clone()
    };
    let wrong = DartInput {
        flat: &unfinished,
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    // A rim with no stretches, a proposer that was never started.
    let bare = sample.mesh();
    let wrong = DartInput {
        mesh: &bare,
        ..input
    };
    assert_eq!(refused(&mut proposer, &wrong), DartRefusal::Mismatch);
    let mut new = DartProposer::new();
    assert!(new.is_done() && new.advance(10));
    assert!(new.best().is_none() && new.refusal().is_none() && new.candidates().is_empty());

    // A cone too small for a mouth clear of the corners of its rim: its
    // stretches are 31 mm long.
    let small = Piece::new(&cone(1, 4, 12, 0.5, 10.0, 0.0), 4);
    assert!(f64::from(small.flat.tight) > TIGHT_NOTE);
    assert_eq!(refused(&mut proposer, &small.input()), DartRefusal::NoMouth);
    // The same in one stretch, 126 mm round: a mouth, and no way from it to
    // the tip that is long enough to stop short of it and still be a dart.
    let round = Piece::new(&cone(1, 2, 12, 0.5, 10.0, 0.0), 1);
    let found = propose(&mut proposer, &round.input());
    check(&round, &round.input(), &proposer);
    assert!(found.is_err() || found.is_ok_and(|dart| dart.length_mm <= 20.0));

    // After every refusal the proposer works as a new one does.
    let again = propose(&mut proposer, &input).expect("a dart");
    let expected = bits(&proposer);
    let mut fresh = DartProposer::new();
    assert_eq!(propose(&mut fresh, &input), Ok(again));
    assert_eq!(bits(&fresh), expected);
}

/// A piece that has a dart where it pulls gets no other there: the apexes
/// would be one on the other. With the apexes free to be anywhere, no
/// candidate starts from a lip of the dart it has, and none crosses it.
#[test]
fn a_piece_with_a_dart_where_it_pulls() {
    let mut proposer = DartProposer::new();
    // The cone slit along a ruling from the rim to its first ring: four
    // stretches of the rim, from the mouth round, and the two lips.
    let (half, rings, sectors) = CONES[0];
    let at = |r: f64, s: f64| {
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        10.0 * r
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    };
    let slit_cone = polar(rings, sectors, true, rings - 1, at);
    let rim = f64::from(rings);
    let quarter = f64::from(sectors / 4);
    let corners = [
        at(rim, 0.0),
        at(1.0, 0.0),
        at(rim, quarter),
        at(rim, 2.0 * quarter),
        at(rim, 3.0 * quarter),
    ];
    let mesh = with_arcs(slit_cone.mesh(), &slit_cone.pos, &corners);
    let lips = mesh.rim_arcs.iter().filter(|arc| arc.kind == RimKind::Dart);
    assert_eq!(lips.count(), 2, "{:?}", mesh.rim_arcs);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&mesh, &slit_cone.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let piece = Piece {
        mesh,
        pos: slit_cone.pos.clone(),
        flat: job.flat().clone(),
    };
    println!(
        "a cone with a dart: pulls by {:.2}%, {:?}",
        100.0 * piece.flat.tight,
        piece.flat.issue
    );
    // What is left pulls around the tip, 10 mm from the apex of the dart.
    assert!(f64::from(piece.flat.tight) > TIGHT_NOTE);
    assert_eq!(
        propose(&mut proposer, &piece.input()),
        Err(DartRefusal::Darted)
    );
    check(&piece, &piece.input(), &proposer);

    proposer.set_apex_apart(Some(0.0));
    let _ = propose(&mut proposer, &piece.input());
    assert_ne!(proposer.candidates().len(), 0);
    check(&piece, &piece.input(), &proposer);
    proposer.set_apex_apart(None);
    assert_eq!(
        propose(&mut proposer, &piece.input()),
        Err(DartRefusal::Darted)
    );
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A piece that pulls somewhere: a cone with its tip and wobbly rings, or a
/// bumpy sheet; its rim in one to five stretches.
fn pulling() -> impl Strategy<Value = (Sample, usize)> {
    let cones = (
        any::<u64>(),
        5..13u32,
        8..22u32,
        0.5..1.35f64,
        7.0..14.0f64,
        0.0..0.3f64,
    )
        .prop_map(|(seed, rings, sectors, half, step, wobble)| {
            cone(seed, rings, sectors, half, step, wobble)
        });
    let sheets =
        (any::<u64>(), 8..15u32, 8..15u32, 15.0..45.0f64).prop_map(|(seed, nx, ny, height)| {
            grid(
                nx,
                ny,
                |i, j| noise(seed ^ 1, f64::from(i), f64::from(j)) > 0.0,
                |i, j| {
                    DVec3::new(
                        12.0 * i + 3.0 * noise(seed ^ 2, i, j),
                        12.0 * j + 3.0 * noise(seed ^ 3, i, j),
                        height * ((0.4 * i).sin() * (0.3 * j).cos() + 0.2 * noise(seed ^ 6, i, j)),
                    )
                },
            )
        });
    (prop_oneof![cones, sheets], 1..6usize)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// On any piece, with any stretches barred: the search ends, in a
    /// proposal that passes the thresholds or in a refusal; every candidate
    /// is a chain that slits into a mesh, from a mouth that may be one; and
    /// the same bytes come out however the work is split, from a new
    /// proposer as from one that has just done another piece.
    #[test]
    fn any_piece_gets_a_dart_or_a_refusal(
        (sample, stretches) in pulling(),
        bar in 0..32u32,
        steps in 1..400u32,
    ) {
        let piece = Piece::new(&sample, stretches);
        let barred: Vec<u32> = (0u32..)
            .zip(&piece.mesh.rim_arcs)
            .map(|(arc, _)| arc)
            .filter(|arc| bar >> arc & 1 == 1)
            .collect();
        let input = DartInput { barred: &barred, ..piece.input() };

        let mut whole = DartProposer::new();
        let found = propose(&mut whole, &input);
        check(&piece, &input, &whole);
        let expected = bits(&whole);
        let paths: Vec<Vec<u32>> = (0..whole.candidates().len())
            .map(|c| whole.path(c).to_vec())
            .collect();

        // A few units at a time, after another piece.
        let other = Piece::new(&cone(3, 6, 10, 0.9, 10.0, 0.0), 2);
        let mut split = DartProposer::new();
        let _ = propose(&mut split, &other.input());
        if split.start(&input).is_ok() {
            let mut calls = 0u32;
            while !split.advance(steps) {
                calls += 1;
                // Every call does something: it ends.
                prop_assert!(calls < 200_000);
                if calls.is_multiple_of(7) {
                    check(&piece, &input, &split);
                }
            }
        }
        prop_assert_eq!(bits(&split), expected);
        prop_assert_eq!(split.best().copied().ok_or(split.refusal()), found.map_err(Some));
        for (c, path) in paths.iter().enumerate() {
            prop_assert_eq!(split.path(c), path.as_slice());
        }
    }
}
