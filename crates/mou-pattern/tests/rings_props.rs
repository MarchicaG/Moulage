//! Rings of free border on the pattern (M8-T02).
//!
//! [`check`] holds for every garment: every free edge, at every place its
//! piece is in, is in one ring or open chain, once; the steps go on from
//! where the one before ended; the lengths add up; the same input gives the
//! same bytes from buffers that held another garment; the order the pieces
//! are given in changes no ring.
//!
//! The random garments are bands of panels round half a body or a whole
//! one, with darts at waist and hem and every kind of centre: what the
//! rings are is known in closed form ([`expected`]). By hand: a sleeve, two
//! legs, one shoulder, a piece that is not flattened yet.
//!
//! The comparison with the loops of the simulation, on the reference
//! garments, is `crates/mou-core/tests/rings_golden.rs`.

#![allow(clippy::float_cmp)]

use glam::DVec2;
use mou_pattern::flatten::FlatPiece;
use mou_pattern::outline::{CentreKind, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, RimArc, RimKind};
use mou_pattern::rings::{Crossing, Place, RingEdge, RingPiece, Rings, rings};
use mou_pattern::seams::{SeamInput, SeamTable, seams};
use proptest::prelude::*;

/// Sums of a few dozen lengths of a metre, in f64.
const SUM_TOL_MM: f64 = 1e-9;

/// A region that is not a piece.
const NOBODY: u32 = 99;

const TRACED: Place = Place {
    copy: false,
    half: false,
};
const COPY: Place = Place {
    copy: true,
    half: false,
};

// ---------------------------------------------------------------------------
// Garments made by hand
// ---------------------------------------------------------------------------

/// What an edge made by hand is.
#[derive(Debug, Clone, Copy)]
enum Side {
    Free,
    /// Gathered by a ratio, and free.
    Gathered(f64),
    /// On the centre.
    Centre(CentreKind),
    /// A side of arc `.0` of the cut, the one on its right if `.1`; across
    /// it is region `.2`.
    Sewn(u32, bool, u32),
    /// A side of arc `.0` whose other side is on this same piece.
    Own(u32, bool),
}

/// A piece: a polygon (y up, counter-clockwise), edge `i` from corner `i`.
#[derive(Debug, Clone)]
struct Made {
    region: u32,
    corners: Vec<(f64, f64)>,
    sides: Vec<Side>,
    copy: bool,
}

/// The piece as the seams and the rings read it.
struct Printed {
    region: u32,
    mesh: PieceMesh,
    outline: PatternPiece,
    centre: Vec<Option<CentreKind>>,
    gather: Vec<f64>,
    copy: bool,
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a small number")
}

impl Made {
    fn new(region: u32, copy: bool, edges: &[((f64, f64), Side)]) -> Self {
        Self {
            region,
            corners: edges.iter().map(|e| e.0).collect(),
            sides: edges.iter().map(|e| e.1).collect(),
            copy,
        }
    }

    fn print(&self) -> Printed {
        let count = small(self.sides.len());
        let mut mesh = PieceMesh::new();
        mesh.rim = (0..count).collect();
        mesh.source = (0..count).collect();
        for (i, side) in (0..).zip(&self.sides) {
            let (arc, reversed, kind) = match *side {
                Side::Sewn(arc, reversed, region) => (arc, reversed, RimKind::Seam { region }),
                Side::Own(arc, reversed) => (arc, reversed, RimKind::Dart),
                _ => (
                    1000 + 100 * self.region + i,
                    false,
                    RimKind::Seam { region: NOBODY },
                ),
            };
            mesh.rim_arcs.push(RimArc {
                arc,
                curve: arc,
                reversed,
                rim: i..i + 1,
                kind,
                sharers: 0..0,
            });
        }
        // The two sides of an arc of its own are the same points of the
        // body, in opposite order.
        for (i, a) in self.sides.iter().enumerate() {
            for (j, b) in self.sides.iter().enumerate() {
                if let (Side::Own(a, false), Side::Own(b, true)) = (a, b)
                    && a == b
                {
                    let n = self.sides.len();
                    mesh.source[(j + 1) % n] = mesh.source[i];
                    mesh.source[j] = mesh.source[(i + 1) % n];
                }
            }
        }
        let flat = FlatPiece {
            uv: self
                .corners
                .iter()
                .map(|&(x, y)| DVec2::new(x, y))
                .collect(),
            ..FlatPiece::default()
        };
        let mut printed = PatternPiece::new();
        outline(&mesh, &flat, &mut OutlineWorkspace::new(), &mut printed);
        assert_eq!(printed.edges.len(), self.sides.len(), "an outline");
        Printed {
            region: self.region,
            mesh,
            outline: printed,
            centre: self
                .sides
                .iter()
                .map(|side| match side {
                    Side::Centre(kind) => Some(*kind),
                    _ => None,
                })
                .collect(),
            gather: self
                .sides
                .iter()
                .map(|side| match side {
                    Side::Gathered(ratio) => *ratio,
                    _ => 1.0,
                })
                .collect(),
            copy: self.copy,
        }
    }
}

fn table_of(garment: &[Printed]) -> SeamTable {
    let inputs: Vec<SeamInput<'_>> = garment
        .iter()
        .map(|piece| SeamInput {
            id: piece.region,
            region: piece.region,
            mesh: &piece.mesh,
            outline: &piece.outline,
            base: &piece.outline,
            centre: &piece.centre,
            fullness: &[],
        })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    table
}

fn pieces_of(garment: &[Printed]) -> Vec<RingPiece<'_>> {
    garment
        .iter()
        .map(|piece| RingPiece {
            outline: &piece.outline,
            centre: &piece.centre,
            gather: &piece.gather,
            copy: piece.copy,
        })
        .collect()
}

/// Closed or not, printed and sewn length of every ring, sorted.
fn lengths(found: &Rings) -> Vec<(bool, f64, f64)> {
    let mut all: Vec<_> = found
        .rings
        .iter()
        .map(|r| (r.closed, r.printed_mm, r.sewn_mm))
        .collect();
    all.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.total_cmp(&b.2))
    });
    all
}

fn same_lengths(a: &[(bool, f64, f64)], b: &[(bool, f64, f64)]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.0 == b.0 && (a.1 - b.1).abs() < SUM_TOL_MM && (a.2 - b.2).abs() < SUM_TOL_MM
        })
}

/// The rings of a garment, with everything that holds for any checked.
fn check(garment: &[Printed]) -> Rings {
    let table = table_of(garment);
    let pieces = pieces_of(garment);
    let mut found = Rings::new();
    rings(&table, &pieces, &mut found);

    // Every free edge at every place, once.
    let mut want = Vec::new();
    for (p, piece) in garment.iter().enumerate() {
        let folded = piece.centre.contains(&Some(CentreKind::Fold));
        for e in 0..piece.outline.edges.len() {
            if piece.centre[e].is_some() || table.seam_of(p, e).is_some() {
                continue;
            }
            for (copy, half) in [(false, false), (false, true), (true, false), (true, true)] {
                if (!copy || piece.copy) && (!half || folded) {
                    want.push((small(p), small(e), copy, half));
                }
            }
        }
    }
    let mut got: Vec<_> = found
        .edges
        .iter()
        .map(|e| (e.piece, e.edge, e.place.copy, e.place.half))
        .collect();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want, "every free edge in one ring or chain");

    // The rings follow each other, the steps too, and the lengths add up.
    let mut at = 0;
    for (k, ring) in found.rings.iter().enumerate() {
        assert_eq!(ring.edges.start, at);
        at = ring.edges.end;
        let edges = found.edges_of(k);
        assert_ne!(edges, []);
        let sum = |f: fn(&RingEdge) -> f64| edges.iter().map(f).sum::<f64>();
        assert!((sum(|e| e.printed_mm) - ring.printed_mm).abs() < SUM_TOL_MM);
        assert!((sum(|e| e.sewn_mm) - ring.sewn_mm).abs() < SUM_TOL_MM);
        for (i, edge) in edges.iter().enumerate() {
            let last = i + 1 == edges.len();
            assert_eq!(edge.next == Crossing::End, last && !ring.closed);
            let piece = &garment[edge.piece as usize];
            assert_eq!(
                edge.printed_mm,
                piece.outline.edges[edge.edge as usize].len_mm
            );
            assert_eq!(
                edge.sewn_mm,
                edge.printed_mm / piece.gather[edge.edge as usize]
            );
            if edge.next == Crossing::End {
                continue;
            }
            // Where it ends and where the next starts.
            let next = &edges[(i + 1) % edges.len()];
            let corner = |e: &RingEdge, end: bool| {
                (e.edge as usize + usize::from(end)) % garment[e.piece as usize].outline.edges.len()
            };
            let (from, to) = (corner(edge, !edge.reversed), corner(next, next.reversed));
            if edge.next == Crossing::Along {
                assert_eq!((edge.piece, from), (next.piece, to), "the same corner");
                assert_eq!(edge.place.copy, next.place.copy);
            }
            for (e, corner) in [(edge, from), (next, to)] {
                assert_eq!(found.through(e.piece as usize, corner, e.place), Some(k));
                assert_eq!(
                    found.step_to(k, e.piece as usize, corner, e.place),
                    Some(i),
                    "the step that comes there"
                );
            }
        }
    }
    assert_eq!(at as usize, found.edges.len());

    // From buffers that held another garment.
    let mut again = Rings::new();
    rings(&table, &pieces[..1], &mut again);
    rings(&table, &pieces, &mut again);
    assert!(again == found, "the buffers show");
    found
}

/// [`check`], and the same rings with the pieces given the other way round.
fn check_made(garment: &[Made]) -> Rings {
    let mut printed: Vec<Printed> = garment.iter().map(Made::print).collect();
    let found = check(&printed);
    printed.reverse();
    let turned = check(&printed);
    assert!(
        same_lengths(&lengths(&found), &lengths(&turned)),
        "the order of the pieces shows"
    );
    found
}

// ---------------------------------------------------------------------------
// Bands of panels
// ---------------------------------------------------------------------------

/// A panel of a band.
#[derive(Debug, Clone)]
struct Panel {
    waist: f64,
    hem: f64,
    /// A dart that opens on the waist, one that opens on the hem.
    darts: [bool; 2],
    /// The ratios waist and hem are gathered by.
    gather: [f64; 2],
}

/// How the band ends at the middle of the body.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ends {
    /// The last panel is sewn to the first: no mirror.
    Round,
    /// Front and back middle; whether the pieces are cut twice.
    Middle([Option<CentreKind>; 2], bool),
}

#[derive(Debug, Clone)]
struct Band {
    panels: Vec<Panel>,
    ends: Ends,
}

const HEIGHT: f64 = 600.0;
/// Half the mouth of a dart, and its depth.
const DART: (f64, f64) = (8.0, 90.0);

impl Band {
    /// Panels from the front middle to the back, each with its left side
    /// towards the one before.
    fn made(&self) -> Vec<Made> {
        let n = small(self.panels.len());
        let middle = |k: usize| match self.ends {
            Ends::Round => unreachable!(),
            Ends::Middle(kinds, _) => kinds[k].map_or(Side::Free, Side::Centre),
        };
        (0..n)
            .zip(&self.panels)
            .map(|(i, panel)| {
                // Arc `i` is between panel `i - 1` and panel `i`, upwards:
                // the panel before is on its left.
                let round = self.ends == Ends::Round;
                let left = match (i, round) {
                    (0, true) if n == 1 => Side::Own(0, true),
                    (0, true) => Side::Sewn(0, true, n - 1),
                    (0, false) => middle(0),
                    _ => Side::Sewn(i, true, i - 1),
                };
                let right = match (i + 1 == n, round) {
                    (true, true) if n == 1 => Side::Own(0, false),
                    (true, true) => Side::Sewn(0, false, 0),
                    (true, false) => middle(1),
                    _ => Side::Sewn(i + 1, false, i + 1),
                };
                let [waist, hem] = panel.gather.map(|ratio| {
                    if ratio > 1.0 {
                        Side::Gathered(ratio)
                    } else {
                        Side::Free
                    }
                });
                let (half, deep) = DART;
                let mut edges = vec![((0.0, 0.0), hem)];
                if panel.darts[1] {
                    let x = 0.5 * panel.hem;
                    edges.extend([
                        ((x - half, 0.0), Side::Own(500 + i, false)),
                        ((x, deep), Side::Own(500 + i, true)),
                        ((x + half, 0.0), hem),
                    ]);
                }
                edges.push(((panel.hem, 0.0), right));
                edges.push(((panel.waist, HEIGHT), waist));
                if panel.darts[0] {
                    let x = 0.5 * panel.waist;
                    edges.extend([
                        ((x + half, HEIGHT), Side::Own(600 + i, false)),
                        ((x, HEIGHT - deep), Side::Own(600 + i, true)),
                        ((x - half, HEIGHT), waist),
                    ]);
                }
                edges.push(((0.0, HEIGHT), left));
                // A piece on the fold is cut once.
                let folded = edges
                    .iter()
                    .any(|e| matches!(e.1, Side::Centre(CentreKind::Fold)));
                let twice = matches!(self.ends, Ends::Middle(_, true));
                Made::new(i, twice && !folded, &edges)
            })
            .collect()
    }

    /// What the rings are: closed or not, printed, sewn; sorted.
    fn expected(&self) -> Vec<(bool, f64, f64)> {
        let border = |k: usize| {
            self.panels.iter().fold((0.0, 0.0), |sum, panel| {
                let width = [panel.waist, panel.hem][k];
                let mouth = if panel.darts[k] { 2.0 * DART.0 } else { 0.0 };
                (
                    sum.0 + width - mouth,
                    sum.1 + (width - mouth) / panel.gather[k],
                )
            })
        };
        let (waist, hem) = (border(0), border(1));
        let mut all = Vec::new();
        match self.ends {
            Ends::Round => all.extend([waist, hem].map(|(p, s)| (true, p, s))),
            Ends::Middle(kinds, twice) => {
                // The length of the free middle: the front is upright, the
                // back leans with the last panel.
                let last = self.panels.last().expect("a panel");
                let lean = f64::hypot(HEIGHT, last.hem - last.waist);
                let open = [HEIGHT, lean];
                // Whether something is across the middle `k` for it to be
                // joined to: the copy, or the half of a panel on the fold.
                let n = self.panels.len();
                let on_fold = |k: usize| kinds[k] == Some(CentreKind::Fold);
                let halved = |k: usize| on_fold(k) || (n == 1 && on_fold(1 - k));
                let both = |k: usize| twice || halved(k);
                // Whether the other half of the garment is there at all.
                let sides = if both(0) && both(1) { 2.0 } else { 1.0 };
                assert!(both(0) == both(1), "a whole garment or a half");
                let joined = [0, 1].map(|k| kinds[k].is_some() && both(k));
                match (joined, kinds.map(|k| k.is_none())) {
                    ([true, true], _) => {
                        all.extend([waist, hem].map(|(p, s)| (true, sides * p, sides * s)));
                    }
                    ([true, false], [_, free]) | ([false, true], [free, _]) => {
                        assert!(free);
                        let k = usize::from(joined[0]);
                        let middle = 2.0 * open[k];
                        all.push((
                            true,
                            sides * (waist.0 + hem.0) + middle,
                            sides * (waist.1 + hem.1) + middle,
                        ));
                    }
                    ([false, false], free) => {
                        // Each half on its own. A middle that should be
                        // sewn and has nothing across stops the walk.
                        let middle: f64 = (0..2).filter(|&k| free[k]).map(|k| open[k]).sum();
                        let one = (waist.0 + hem.0 + middle, waist.1 + hem.1 + middle);
                        for _ in 0..if twice { 2 } else { 1 } {
                            if free == [false, false] {
                                all.extend([waist, hem].map(|(p, s)| (false, p, s)));
                            } else {
                                all.push((free == [true, true], one.0, one.1));
                            }
                        }
                    }
                }
            }
        }
        all.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.total_cmp(&b.2))
        });
        all
    }
}

fn panel() -> impl Strategy<Value = Panel> {
    let ratio = || prop_oneof![Just(1.0), 1.1..3.0_f64];
    (
        80.0..300.0_f64,
        80.0..500.0_f64,
        any::<[bool; 2]>(),
        (ratio(), ratio()),
    )
        .prop_map(|(waist, hem, darts, (a, b))| Panel {
            waist,
            hem,
            darts,
            gather: [a, b],
        })
}

fn band() -> impl Strategy<Value = Band> {
    let kind = || {
        prop_oneof![
            Just(None),
            Just(Some(CentreKind::Fold)),
            Just(Some(CentreKind::Seam)),
            Just(Some(CentreKind::Open)),
        ]
    };
    let ends = prop_oneof![
        1 => Just(Ends::Round),
        4 => ((kind(), kind()), any::<bool>()).prop_map(|((a, b), twice)| {
            // Without the copies nothing can be on the fold: the mirror is
            // off.
            let off = |k: Option<CentreKind>| k.filter(|k| twice || *k != CentreKind::Fold);
            Ends::Middle([off(a), off(b)], twice)
        }),
    ];
    (prop::collection::vec(panel(), 1..5), ends).prop_map(|(panels, ends)| Band { panels, ends })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_rings_of_a_band_are_those_of_the_closed_form(band in band()) {
        let found = check_made(&band.made());
        prop_assert_eq!(found.missing, 0);
        let (got, want) = (lengths(&found), band.expected());
        prop_assert!(same_lengths(&got, &want), "{:?}\n{:?}", got, want);
    }

    /// Any piece taken away, or not flattened yet: never a panic, the free
    /// edges that are left still in one ring or chain each.
    #[test]
    fn a_band_with_a_hole_still_has_every_edge_once(
        band in band(),
        at in any::<prop::sample::Index>(),
        flat in any::<bool>(),
    ) {
        let mut printed: Vec<Printed> = band.made().iter().map(Made::print).collect();
        let k = at.index(printed.len());
        if flat && printed.len() > 1 {
            printed.remove(k);
            prop_assert_eq!(check(&printed).missing, 0);
        } else {
            printed[k].outline.clear();
            prop_assert_eq!(check(&printed).missing, 1);
        }
    }
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

/// The closed rings as (printed length, crossings), sorted by length.
fn closed(found: &Rings) -> Vec<(f64, Vec<Crossing>)> {
    let mut all: Vec<_> = found
        .closed()
        .map(|(k, r)| {
            (
                r.printed_mm,
                found.edges_of(k).iter().map(|e| e.next).collect(),
            )
        })
        .collect();
    all.sort_by(|a: &(f64, Vec<Crossing>), b| a.0.total_cmp(&b.0));
    all
}

fn plain(waist: f64) -> Panel {
    Panel {
        waist,
        hem: waist,
        darts: [false; 2],
        gather: [1.0; 2],
    }
}

/// A skirt open down the back: the ring says where, on both borders, and a
/// centre that is sewn does not.
#[test]
fn an_open_centre_is_crossed_and_said() {
    for (back, opens) in [(CentreKind::Open, 1), (CentreKind::Seam, 0)] {
        let skirt = Band {
            panels: vec![plain(200.0), plain(150.0)],
            ends: Ends::Middle([Some(CentreKind::Fold), Some(back)], true),
        };
        let found = check_made(&skirt.made());
        let rings = closed(&found);
        assert_eq!(rings.len(), 2);
        for (mm, crossings) in &rings {
            assert_eq!(*mm, 700.0);
            let count = |c: Crossing| crossings.iter().filter(|x| **x == c).count();
            assert_eq!(count(Crossing::Open), opens);
            // The fold, and the two side seams.
            assert_eq!(count(Crossing::Along), 1);
            assert_eq!(crossings.len(), 4);
        }
        // An opening along the back reaches one border with each end.
        let back_edge = 1;
        let ends = [back_edge, back_edge + 1].map(|c| found.through(1, c, TRACED));
        assert!(ends[0].is_some() && ends[1].is_some() && ends[0] != ends[1]);
        assert_eq!(ends, [1, 2].map(|c| found.through(1, c, COPY)));
        assert_eq!(found.through(1, 4, TRACED), None, "no such corner");
        assert_eq!(found.through(2, 0, TRACED), None, "no such piece");
    }
}

/// Front and back of trousers, each cut twice: centre seam down to the
/// crotch, inseam, hem, side.
#[test]
fn two_legs_have_a_waist_and_a_hem_each() {
    let leg = |region: u32, other: u32, front: bool| {
        // The front has its centre on the left, the back on the right.
        let centre = Side::Centre(CentreKind::Seam);
        if front {
            Made::new(
                region,
                true,
                &[
                    ((0.0, 0.0), Side::Free),
                    ((200.0, 0.0), Side::Sewn(1, false, other)),
                    ((200.0, 900.0), Side::Free),
                    ((30.0, 900.0), centre),
                    ((-40.0, 650.0), Side::Sewn(2, true, other)),
                ],
            )
        } else {
            Made::new(
                region,
                true,
                &[
                    ((0.0, 0.0), Side::Free),
                    ((220.0, 0.0), Side::Sewn(2, false, other)),
                    ((280.0, 650.0), centre),
                    ((190.0, 900.0), Side::Free),
                    ((0.0, 900.0), Side::Sewn(1, true, other)),
                ],
            )
        }
    };
    let found = check_made(&[leg(0, 1, true), leg(1, 0, false)]);
    let mm: Vec<f64> = closed(&found).iter().map(|r| r.0).collect();
    assert_eq!(mm, [420.0, 420.0, 720.0]);
    assert_eq!(found.rings.len(), 3);
    // The crotch, where four pieces meet, is on no border.
    assert_eq!(found.through(0, 4, TRACED), None);
}

/// Front and back of a bodice from the neck, the side seam, the armhole;
/// `sleeve` region 2 or nobody.
fn bodice(sleeve: bool) -> [Made; 2] {
    let armhole = |arc: u32, reversed: bool| {
        if sleeve {
            Side::Sewn(arc, reversed, 2)
        } else {
            Side::Free
        }
    };
    [
        Made::new(
            0,
            false,
            &[
                ((0.0, 0.0), Side::Free),
                ((240.0, 0.0), Side::Sewn(1, false, 1)),
                ((240.0, 200.0), armhole(3, false)),
                ((180.0, 400.0), Side::Sewn(2, false, 1)),
                ((80.0, 430.0), Side::Free),
                ((0.0, 350.0), Side::Centre(CentreKind::Fold)),
            ],
        ),
        Made::new(
            1,
            true,
            &[
                ((0.0, 0.0), Side::Free),
                ((240.0, 0.0), Side::Centre(CentreKind::Seam)),
                ((240.0, 420.0), Side::Free),
                ((160.0, 430.0), Side::Sewn(2, true, 0)),
                ((60.0, 400.0), armhole(4, false)),
                ((0.0, 200.0), Side::Sewn(1, true, 0)),
            ],
        ),
    ]
}

#[test]
fn a_sleeve_takes_the_armholes_and_brings_its_own_ends() {
    let bare = check_made(&bodice(false));
    // Two armholes, neck, waist.
    assert_eq!(closed(&bare).len(), 4);
    let armhole = f64::hypot(60.0, 200.0) * 2.0;
    let count = |found: &Rings, mm: f64| {
        closed(found)
            .iter()
            .filter(|r| (r.0 - mm).abs() < SUM_TOL_MM)
            .count()
    };
    assert_eq!(count(&bare, armhole), 2);

    let [front, back] = bodice(true);
    // The cap in two stretches, the seam under the arm on both sides.
    let sleeve = Made::new(
        2,
        true,
        &[
            ((0.0, 0.0), Side::Gathered(1.6)),
            ((250.0, 0.0), Side::Own(5, false)),
            ((330.0, 300.0), Side::Sewn(4, true, 1)),
            ((125.0, 420.0), Side::Sewn(3, true, 0)),
            ((-80.0, 300.0), Side::Own(5, true)),
        ],
    );
    let found = check_made(&[front, back, sleeve]);
    let rings = closed(&found);
    assert_eq!((rings.len(), found.rings.len()), (4, 4));
    assert_eq!(count(&found, armhole), 0);
    assert_eq!(count(&found, 250.0), 2, "the two ends of the sleeves");
    for (k, ring) in found.closed().filter(|(_, r)| r.printed_mm == 250.0) {
        assert_eq!(ring.sewn_mm, 250.0 / 1.6);
        // One edge, sewn to itself end to end.
        assert_eq!(found.edges_of(k).len(), 1);
        assert!(matches!(found.edges_of(k)[0].next, Crossing::Seam(_)));
    }
}

/// A bodice drawn whole, with one shoulder: the neckline goes on into the
/// armhole of the bare side, one ring; the other armhole is its own.
#[test]
fn one_shoulder_has_neckline_and_armhole_in_one_ring() {
    let side = |region: u32, other: u32, first: bool| {
        // The back is the front seen from behind: the shoulder is on its
        // other end.
        if first {
            Made::new(
                region,
                false,
                &[
                    ((0.0, 0.0), Side::Free),
                    ((400.0, 0.0), Side::Sewn(1, false, other)),
                    ((400.0, 200.0), Side::Free),
                    ((350.0, 400.0), Side::Sewn(2, false, other)),
                    ((250.0, 400.0), Side::Free),
                    ((0.0, 200.0), Side::Sewn(3, true, other)),
                ],
            )
        } else {
            Made::new(
                region,
                false,
                &[
                    ((0.0, 0.0), Side::Free),
                    ((400.0, 0.0), Side::Sewn(3, false, other)),
                    ((400.0, 200.0), Side::Free),
                    ((150.0, 400.0), Side::Sewn(2, true, other)),
                    ((50.0, 400.0), Side::Free),
                    ((0.0, 200.0), Side::Sewn(1, true, other)),
                ],
            )
        }
    };
    let found = check_made(&[side(0, 1, true), side(1, 0, false)]);
    let mm: Vec<f64> = closed(&found).iter().map(|r| r.0).collect();
    let want = [
        2.0 * f64::hypot(50.0, 200.0),
        2.0 * f64::hypot(250.0, 200.0),
        800.0,
    ];
    assert_eq!(mm.len(), 3);
    for (got, want) in mm.iter().zip(want) {
        assert!((got - want).abs() < SUM_TOL_MM, "{got} {want}");
    }
}

/// The back is not flattened yet: no ring closes, and it is said.
#[test]
fn a_piece_that_is_not_flattened_leaves_open_chains() {
    let mut printed: Vec<Printed> = bodice(false).iter().map(Made::print).collect();
    printed[1].outline.clear();
    let found = check(&printed);
    assert_eq!(found.missing, 1);
    // Waist and neck of the front on the fold, and its two armholes.
    assert_eq!((found.rings.len(), found.closed().count()), (4, 0));
    // Nothing at all.
    let mut none = found.clone();
    rings(&SeamTable::new(), &[], &mut none);
    assert_eq!(
        (none.rings.len(), none.edges.len(), none.missing),
        (0, 0, 0)
    );
}

/// Two darts side by side, their mouths at one corner: one point of the
/// garment with two ends, one ring.
#[test]
fn two_darts_at_one_corner_are_crossed_in_one_step() {
    let piece = Made::new(
        0,
        false,
        &[
            ((0.0, 0.0), Side::Free),
            ((400.0, 0.0), Side::Free),
            ((400.0, 300.0), Side::Free),
            ((220.0, 300.0), Side::Own(1, false)),
            ((210.0, 200.0), Side::Own(1, true)),
            ((200.0, 300.0), Side::Own(2, false)),
            ((190.0, 200.0), Side::Own(2, true)),
            ((180.0, 300.0), Side::Free),
            ((0.0, 300.0), Side::Free),
        ],
    );
    let found = check_made(&[piece]);
    let rings = closed(&found);
    assert_eq!((found.rings.len(), rings.len()), (1, 1));
    let over = rings[0].1.iter().filter(|c| **c != Crossing::Along);
    assert_eq!(over.collect::<Vec<_>>(), [&Crossing::Seam(0)]);
}

/// Three pieces and more sewn along one line, which no cut gives: four ends
/// at one point, and the walk does not guess which goes on into which.
#[test]
fn more_than_two_ends_at_a_point_are_open_chains() {
    let panel = |region: u32, arc: u32, left: bool| {
        let sewn = Side::Sewn(arc, !left, if left { region + 1 } else { region - 1 });
        let (right, left) = if left {
            (sewn, Side::Free)
        } else {
            (Side::Free, sewn)
        };
        Made::new(
            region,
            false,
            &[
                ((0.0, 0.0), Side::Free),
                ((100.0, 0.0), right),
                ((100.0, 300.0), Side::Free),
                ((0.0, 300.0), left),
            ],
        )
    };
    let garment = [(0, 1, true), (1, 1, false), (2, 2, true), (3, 2, false)]
        .map(|(r, a, l)| panel(r, a, l).print());
    let mut table = table_of(&garment);
    let pieces = pieces_of(&garment);
    let mut found = Rings::new();
    rings(&table, &pieces, &mut found);
    assert_eq!((found.rings.len(), found.closed().count()), (2, 2));

    let mut extra = table.seams[0];
    extra.sides[1] = table.seams[1].sides[1];
    table.seams.push(extra);
    // And one that names what is not there.
    extra.sides[1].piece = 7;
    table.seams.push(extra);
    rings(&table, &pieces, &mut found);
    // Each piece keeps its three free edges, in a chain of its own.
    assert_eq!((found.rings.len(), found.closed().count()), (4, 0));
    assert!(found.rings.iter().all(|r| r.edges.len() == 3));
    assert!(found.rings.iter().all(|r| r.printed_mm == 500.0));
}
