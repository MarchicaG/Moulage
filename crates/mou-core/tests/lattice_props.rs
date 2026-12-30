//! The rule that chooses the cut of the lattice of each piece (`scene::lattice`, D188), on
//! seams made by hand: what must hold whatever the pieces are.
#![cfg(not(target_arch = "wasm32"))]

use glam::DVec2;
use mou_core::scene::lattice::{
    BIAS_DIAGONALS, BIAS_LEAN_DEG, BIAS_SEAM_MIN_MM, PLAIN_DIAGONALS, cuts, lean_deg,
    seam_on_the_bias,
};
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{Seam, SeamKind, SeamSide};
use mou_sim::mesh::Diagonals;
use proptest::prelude::*;

/// A piece whose stretches are the straight lines `chords`, one after the other from the
/// origin. It need not close: the rule reads the ends of a stretch and its length.
fn piece(chords: &[DVec2]) -> PatternPiece {
    let mut out = PatternPiece::new();
    let mut at = DVec2::ZERO;
    out.points.push(at);
    for (e, chord) in chords.iter().enumerate() {
        at += *chord;
        out.points.push(at);
        let e = u32::try_from(e).expect("few stretches");
        out.edges.push(PatternEdge {
            arc: e,
            curve: e,
            kind: RimKind::Seam { region: 0 },
            line: e..e + 2,
            len_mm: chord.length(),
        });
    }
    out
}

/// A seam between stretch `a.1` of piece `a.0` and stretch `b.1` of piece `b.0`.
fn seam(kind: SeamKind, a: (u32, u32), b: (u32, u32)) -> Seam {
    let side = |(piece, edge): (u32, u32), reversed| SeamSide {
        piece,
        edge,
        reversed,
        twin: false,
    };
    Seam {
        arc: 0,
        curve: 0,
        kind,
        sides: [side(a, false), side(b, true)],
        label: 0,
        len_mm: [f64::NAN; 2],
        fullness: [1.0; 2],
        run: 0,
    }
}

fn cut_of(pieces: &[PatternPiece], seams: &[Seam]) -> Vec<Diagonals> {
    let mut out = vec![BIAS_DIAGONALS; 7];
    cuts(|i| pieces.get(i), pieces.len(), seams, &mut out);
    out
}

/// A chord of the given length leaning by `lean` degrees from the grain.
fn leaning(long: f64, lean: f64) -> DVec2 {
    let (sin, cos) = lean.to_radians().sin_cos();
    DVec2::new(long * sin, long * cos)
}

/// The two cuts are two: the rule would choose nothing otherwise.
#[test]
fn the_two_cuts_differ() {
    assert_ne!(PLAIN_DIAGONALS, BIAS_DIAGONALS);
    // The full bias is within the band, and the grain and the weft are not.
    const { assert!(0.0 < BIAS_LEAN_DEG[0] && BIAS_LEAN_DEG[0] < 45.0) };
    const { assert!(45.0 < BIAS_LEAN_DEG[1] && BIAS_LEAN_DEG[1] < 90.0) };
}

/// How far from a limit the seams of [`astride_the_limits`] are: 0.1° of lean, 1 mm of
/// length.
const ASTRIDE_DEG: f64 = 0.1;
const ASTRIDE_MM: f64 = 1.0;

/// Seams a little to one side and to the other of each limit: the lean towards the grain,
/// the lean towards the weft, the length. One side of the limit chooses the chessboard for
/// the two pieces, the other leaves them; a seam with one side on each side of a limit
/// counts as on the bias, for both pieces (they are cut alike, whichever side says so); and
/// the limits themselves are within.
#[test]
fn astride_the_limits() {
    let long = BIAS_SEAM_MIN_MM + 200.0;
    let [low, high] = BIAS_LEAN_DEG;
    let middle = f64::midpoint(low, high);
    // (the stretch of the front, the stretch of the back, on the bias)
    let cases = [
        // Towards the grain.
        ((long, low - ASTRIDE_DEG), (long, low - ASTRIDE_DEG), false),
        ((long, low + ASTRIDE_DEG), (long, low + ASTRIDE_DEG), true),
        ((long, low - ASTRIDE_DEG), (long, low + ASTRIDE_DEG), true),
        // Towards the weft.
        (
            (long, high + ASTRIDE_DEG),
            (long, high + ASTRIDE_DEG),
            false,
        ),
        ((long, high - ASTRIDE_DEG), (long, high - ASTRIDE_DEG), true),
        ((long, high - ASTRIDE_DEG), (long, high + ASTRIDE_DEG), true),
        // The length: 249 and 251 mm.
        (
            (BIAS_SEAM_MIN_MM - ASTRIDE_MM, middle),
            (BIAS_SEAM_MIN_MM - ASTRIDE_MM, middle),
            false,
        ),
        (
            (BIAS_SEAM_MIN_MM + ASTRIDE_MM, middle),
            (BIAS_SEAM_MIN_MM + ASTRIDE_MM, middle),
            true,
        ),
        (
            (BIAS_SEAM_MIN_MM - ASTRIDE_MM, middle),
            (BIAS_SEAM_MIN_MM + ASTRIDE_MM, middle),
            true,
        ),
        // Long enough and off the band, within the band and short: neither.
        (
            (long, low - ASTRIDE_DEG),
            (BIAS_SEAM_MIN_MM - ASTRIDE_MM, middle),
            false,
        ),
    ];
    for (front, back, on) in cases {
        let pieces = [
            piece(&[leaning(front.0, front.1)]),
            piece(&[leaning(back.0, back.1)]),
            piece(&[leaning(long, 0.0)]),
        ];
        let side = seam(SeamKind::Join, (0, 0), (1, 0));
        let want = if on { BIAS_DIAGONALS } else { PLAIN_DIAGONALS };
        assert_eq!(
            cut_of(&pieces, &[side]),
            [want, want, PLAIN_DIAGONALS],
            "{front:?} sewn to {back:?}"
        );
    }
    // The limits themselves are within: a seam exactly as long as the least, leaning a hair
    // inside each limit (the chord of a point at a limit is not the limit to the last bit).
    for lean in [low + 1e-9, high - 1e-9] {
        let chord = leaning(BIAS_SEAM_MIN_MM, lean);
        assert!(
            seam_on_the_bias(BIAS_SEAM_MIN_MM, DVec2::ZERO, chord),
            "{lean}"
        );
    }
}

/// The side seam of a skirt on the full bias chooses the chessboard for its two pieces and
/// leaves a third piece, sewn to one of them on the grain, as it was; the same seam as the
/// lips of a dart chooses nothing.
#[test]
fn the_two_pieces_of_a_seam_on_the_bias_and_no_other() {
    let front = piece(&[leaning(540.0, 45.0), leaning(200.0, 90.0)]);
    let back = piece(&[leaning(540.0, 45.0)]);
    let bodice = piece(&[leaning(200.0, 90.0), leaning(400.0, 0.0)]);
    let pieces = [front, back, bodice];
    let side = seam(SeamKind::Join, (0, 0), (1, 0));
    let waist = seam(SeamKind::Join, (0, 1), (2, 0));
    assert_eq!(
        cut_of(&pieces, &[side, waist]),
        [BIAS_DIAGONALS, BIAS_DIAGONALS, PLAIN_DIAGONALS]
    );
    assert_eq!(cut_of(&pieces, &[waist]), [PLAIN_DIAGONALS; 3]);
    let dart = seam(SeamKind::Dart, (0, 0), (0, 0));
    assert_eq!(cut_of(&pieces, &[dart, waist]), [PLAIN_DIAGONALS; 3]);
    // A seam that names a piece or a stretch that is not there chooses nothing.
    let lost = seam(SeamKind::Join, (0, 9), (5, 0));
    assert_eq!(cut_of(&pieces, &[lost]), [PLAIN_DIAGONALS; 3]);
    assert_eq!(cut_of(&[], &[side]), []);
}

proptest! {
    /// The lean is that of the line, not of the way it is walked or of the side of the
    /// table it is seen from: the same for the chord reversed, mirrored (the copy of a piece
    /// cut twice) and upside down; between 0 and 90; and a right angle turns it into its
    /// complement.
    #[test]
    fn the_lean_is_of_the_line(x in -900.0_f64..900.0, y in -900.0_f64..900.0) {
        prop_assume!(x.hypot(y) > 1e-6);
        let lean = lean_deg(DVec2::new(x, y));
        prop_assert!((0.0..=90.0).contains(&lean));
        for other in [DVec2::new(-x, -y), DVec2::new(-x, y), DVec2::new(x, -y)] {
            prop_assert_eq!(lean_deg(other).to_bits(), lean.to_bits());
        }
        prop_assert!((lean_deg(DVec2::new(-y, x)) - (90.0 - lean)).abs() < 1e-9);
    }

    /// A stretch is on the bias by its length and its lean alone, wherever it is on the
    /// table and whichever end comes first; one that is, is still when it is longer.
    #[test]
    fn on_the_bias_by_length_and_lean(
        len in 1.0_f64..1500.0,
        lean in 0.0_f64..90.0,
        at in (-2000.0_f64..2000.0, -2000.0_f64..2000.0),
        more in 1.0_f64..3.0,
    ) {
        let chord = leaning(len, lean);
        let from = DVec2::new(at.0, at.1);
        let on = seam_on_the_bias(len, DVec2::ZERO, chord);
        // Off the limits by more than the rounding of a point moved across the table.
        let clear = (lean - BIAS_LEAN_DEG[0]).abs() > 1e-6 && (lean - BIAS_LEAN_DEG[1]).abs() > 1e-6;
        if clear {
            prop_assert_eq!(seam_on_the_bias(len, from, from + chord), on);
            prop_assert_eq!(seam_on_the_bias(len, from + chord, from), on);
            prop_assert_eq!(
                on,
                len >= BIAS_SEAM_MIN_MM && lean > BIAS_LEAN_DEG[0] && lean < BIAS_LEAN_DEG[1]
            );
        }
        if on {
            prop_assert!(seam_on_the_bias(len * more, DVec2::ZERO, chord * more));
        }
    }

    /// Whatever the seams: the two pieces of a seam with a side on the bias are cut like a
    /// chessboard; a piece is cut so only if it has such a seam; the order of the seams and
    /// which side comes first change nothing; and the buffer is written whole.
    #[test]
    fn both_pieces_of_a_seam_and_no_spreading(
        chords in prop::collection::vec(
            prop::collection::vec((50.0_f64..900.0, 0.0_f64..90.0), 1..4),
            1..6,
        ),
        joins in prop::collection::vec((0_usize..6, 0_usize..4, 0_usize..6, 0_usize..4, any::<bool>()), 0..8),
    ) {
        let pieces: Vec<PatternPiece> = chords
            .iter()
            .map(|c| piece(&c.iter().map(|&(len, lean)| leaning(len, lean)).collect::<Vec<_>>()))
            .collect();
        let pick = |p: usize, e: usize| {
            let p = p % pieces.len();
            (u32::try_from(p).unwrap(), u32::try_from(e % pieces[p].edges.len()).unwrap())
        };
        let seams: Vec<Seam> = joins
            .iter()
            .map(|&(p, e, q, f, dart)| {
                let kind = if dart { SeamKind::Dart } else { SeamKind::Join };
                seam(kind, pick(p, e), pick(q, f))
            })
            .collect();
        let cut = cut_of(&pieces, &seams);
        prop_assert_eq!(cut.len(), pieces.len());

        let on = |side: &SeamSide| {
            let outline = &pieces[side.piece as usize];
            let edge = &outline.edges[side.edge as usize];
            seam_on_the_bias(
                edge.len_mm,
                outline.points[edge.line.start as usize],
                outline.points[edge.line.end as usize - 1],
            )
        };
        let mut wanted = vec![PLAIN_DIAGONALS; pieces.len()];
        for s in seams.iter().filter(|s| s.kind == SeamKind::Join) {
            if s.sides.iter().any(on) {
                for side in &s.sides {
                    wanted[side.piece as usize] = BIAS_DIAGONALS;
                }
                // Both pieces of the seam, the same cut.
                prop_assert_eq!(cut[s.sides[0].piece as usize], cut[s.sides[1].piece as usize]);
            }
        }
        prop_assert_eq!(&cut, &wanted);

        let mut turned: Vec<Seam> = seams.iter().rev().copied().collect();
        for s in &mut turned {
            s.sides.swap(0, 1);
        }
        prop_assert_eq!(cut_of(&pieces, &turned), cut);
    }
}
