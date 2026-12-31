//! The garment packed as it is made (M8, "rigidezza"; `pack_stiffened`): a hinge across
//! every seam, every hinge as many times as stiff as the layers of cloth at its edge.
//!
//! - with every factor 1 the garment is that of `pack_taped` to the byte, the hinges of the
//!   seams after it;
//! - the hinge across a seam between two halves of a sheet is the hinge the whole sheet has
//!   there, flat where the cloth goes straight on;
//! - a factor `s` is a bending stiffness `s` times as large: the same motion, in the
//!   reference solver, as the cloth of before in a fabric `s` times as stiff to bend;
//! - no hinge across a seam that starts apart, along a cord, or of a triangle with itself;
//! - whatever the sheets, the links and the factors: a cloth the solver takes, weights that
//!   sum to zero, the same bytes from buffers that held another garment.

// Floats are compared to the bit here: the same bytes is the point.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

mod cpu_common;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{Fabric, Hinge, Link, NoCollider, Settings, Uniforms, step};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Flounced, Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, SEAM_HINGE_GAP_MM,
    pack_flounced, pack_stiffened, pack_taped,
};
use mou_sim::sew::Loops;
use proptest::prelude::*;

/// Side of the lattice of these sheets, mm.
const PITCH: f64 = 10.0;

/// How far the weights of a hinge across a seam may be from those of the same hinge inside
/// a sheet, relative: the same cotangents from coordinates shifted by the width of a sheet.
const WEIGHT_TOL: f32 = 1e-5;

/// How far the sum of the four weights of a hinge may be from zero, as a share of the
/// largest: `k[0]` is minus the sum of the others in `f32`, so a rounding of that sum.
const SUM_TOL: f32 = 1e-5;

/// How far `Σ kᵢxᵢ` of a flat hinge may be from zero, 1/mm·mm: weights of order 0.1 on
/// coordinates of order 100 in `f32`.
const FLAT_TOL: f32 = 1e-4;

/// How far two runs of the reference solver that are the same in exact arithmetic may end
/// apart, mm: the factor is in the weights in one and in the compliance in the other, so
/// every correction differs by a rounding, over ten substeps of a sheet that moves by
/// millimetres.
const SAME_MOTION_TOL_MM: f32 = 1e-3;

/// A sheet as the mesh of a piece: its lattice is its fabric.
fn mesh_of(sheet: &Sheet) -> SimMesh {
    SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    }
}

fn input<'a>(
    pieces: &'a [PackPiece<'a>],
    positions: &'a [Vec3],
    links: &'a [Link],
) -> PackInput<'a> {
    PackInput {
        pieces,
        positions: Positions::F32(positions),
        metric0: Metric::Paper,
        links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_NONE,
    }
}

fn plain(input: &PackInput<'_>) -> Garment {
    let mut garment = Garment::new();
    pack_taped(
        input,
        &Loops::new(),
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    garment
}

fn stiffened(input: &PackInput<'_>, times: &[f32]) -> Garment {
    let mut garment = Garment::new();
    pack_stiffened(
        input,
        &Loops::new(),
        times,
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    garment
}

/// Two sheets of `nx × ny` squares side by side, the right side of the first sewn to the
/// left side of the second vertex for vertex, pairs that start `gap` apart: the sheet, the
/// start (the second sheet beside the first, flat) and the links.
fn two_halves(nx: usize, ny: usize, gap: f32) -> (Sheet, Vec<Vec3>, Vec<Link>) {
    let sheet = Sheet::new(nx, ny, PITCH, Diagonals::Same);
    let n = sheet.vertex_count();
    let width = (nx as f64 * PITCH) as f32;
    let at = |p: &DVec2, shift: f32| Vec3::new(p.x as f32 + shift, p.y as f32, 0.0);
    let start = sheet
        .xy
        .iter()
        .map(|p| at(p, 0.0))
        .chain(sheet.xy.iter().map(|p| at(p, width)))
        .collect();
    let links = (0..=ny)
        .map(|j| Link {
            a: sheet.index(nx, j) as u32,
            b: (n + sheet.index(0, j)) as u32,
            rest0: gap,
            rest1: 0.0,
        })
        .collect();
    (sheet, start, links)
}

/// The hinges of `garment` between vertices of two pieces, or of one piece with `v[0]` and
/// `v[1]` on its border: those after the first `inside`.
fn across(garment: &Garment, inside: usize) -> &[Hinge] {
    &garment.hinges[inside..]
}

#[test]
fn with_every_factor_one_the_garment_is_the_one_of_before_and_the_seams_come_after() {
    let (sheet, start, links) = two_halves(4, 6, 0.0);
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }; 2];
    let input = input(&pieces, &start, &links);
    let before = plain(&input);
    let ones = vec![1.0; start.len()];
    let after = stiffened(&input, &ones);

    let inside = before.hinges.len();
    assert_eq!(&after.hinges[..inside], &before.hinges[..]);
    // Two hinges for every edge of the seam, one on each side.
    assert_eq!(after.hinges.len(), inside + 2 * sheet.ny);
    // Everything but the hinges and their table, to the byte.
    let (a, b) = (after.bytes(), before.bytes());
    for (k, (mine, theirs)) in a.all().iter().zip(b.all()).enumerate() {
        if *mine != theirs {
            assert!(
                [a.hinges, a.vert_hinge_offsets, a.vert_hinge_entries].contains(mine),
                "buffer {k} is another"
            );
        }
    }
    assert!(!after.same_but_stiffness(&before), "other hinges");

    // And a garment with no seam at all is the one of before, hinges included.
    let alone = stiffened(&self::input(&pieces, &start, &[]), &ones);
    assert_eq!(
        alone.bytes().all(),
        plain(&self::input(&pieces, &start, &[])).bytes().all()
    );
}

#[test]
#[allow(clippy::many_single_char_names)]
fn the_hinge_across_a_seam_is_the_one_the_whole_sheet_has_there() {
    let (nx, ny) = (4, 6);
    let (sheet, start, links) = two_halves(nx, ny, 0.0);
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }; 2];
    let ones = vec![1.0; start.len()];
    let sewn = stiffened(&input(&pieces, &start, &links), &ones);
    let n = sheet.vertex_count() as u32;

    // The same cloth in one piece.
    let whole = Sheet::new(2 * nx, ny, PITCH, Diagonals::Same);
    let whole_mesh = mesh_of(&whole);
    let whole_pieces = [PackPiece {
        mesh: &whole_mesh,
        piece: 0,
    }];
    let whole_start: Vec<Vec3> = whole
        .xy
        .iter()
        .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
        .collect();
    let one = plain(&input(&whole_pieces, &whole_start, &[]));

    let seam = across(&sewn, sewn.hinges.len() - 2 * ny);
    let on_first = seam.iter().filter(|h| h.v[0] < n).count();
    assert_eq!(on_first, ny, "as many on each side");
    for hinge in seam {
        let [i, j, k, l] = hinge.v;
        // The two ends on one sheet with its far corner, the other corner on the other.
        let side = i < n;
        assert!(
            (j < n) == side && (k < n) == side && (l < n) != side,
            "{hinge:?}"
        );
        let sum: f32 = hinge.k.iter().sum();
        let largest = hinge.k.iter().fold(0.0_f32, |m, k| m.max(k.abs()));
        assert!(sum.abs() <= SUM_TOL * largest, "{hinge:?}");
        // Flat where the second sheet lies beside the first.
        let q = (0..4).fold(Vec3::ZERO, |q, c| {
            let [x, y, z, _] = sewn.positions[hinge.v[c] as usize];
            q + Vec3::new(x, y, z) * hinge.k[c]
        });
        assert!(q.length() < FLAT_TOL, "{hinge:?}: {q}");
        // The hinge of the whole sheet on the same four places, at half the stiffness: the
        // weights are square roots.
        let place = |v: u32| {
            let p = start[v as usize];
            whole_start
                .iter()
                .position(|w| w.distance(p) < 1e-3)
                .expect("a vertex of the whole sheet") as u32
        };
        let there = [place(i), place(j), place(k), place(l)];
        let theirs = one
            .hinges
            .iter()
            .find(|h| h.v[..2] == there[..2] || [h.v[1], h.v[0]] == there[..2])
            .expect("the hinge of the whole sheet");
        for (mine, place) in hinge.k.iter().zip(there) {
            let at = theirs
                .v
                .iter()
                .position(|&v| v == place)
                .expect("the same vertex");
            assert!(
                (mine * std::f32::consts::SQRT_2 - theirs.k[at]).abs() <= WEIGHT_TOL * largest,
                "{hinge:?} against {theirs:?}"
            );
        }
    }
}

/// Nothing of a seam depends on which of its pieces comes first: with the two the other way round
/// the hinges are the same on the same places, to the bit.
#[test]
fn the_hinges_of_a_seam_are_the_same_whichever_piece_is_first() {
    let (sheet, start, links) = two_halves(4, 6, 0.0);
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }; 2];
    let n = sheet.vertex_count() as u32;
    let turned = |v: u32| (v + n) % (2 * n);
    let start_turned: Vec<Vec3> = (0..2 * n).map(|v| start[turned(v) as usize]).collect();
    let mut links_turned: Vec<Link> = (links.iter())
        .map(|l| Link {
            a: turned(l.a).min(turned(l.b)),
            b: turned(l.a).max(turned(l.b)),
            ..*l
        })
        .collect();
    links_turned.sort_unstable_by_key(|l| (l.a, l.b));
    let ones = vec![1.0; start.len()];
    let seam = |start: &[Vec3], links: &[Link], name: &dyn Fn(u32) -> u32| {
        let garment = stiffened(&input(&pieces, start, links), &ones);
        let mut hinges: Vec<_> = across(&garment, garment.hinges.len() - 2 * sheet.ny)
            .iter()
            .map(|h| (h.v.map(name), h.k.map(f32::to_bits)))
            .collect();
        hinges.sort_unstable();
        hinges
    };
    let one_way = seam(&start, &links, &|v| v);
    assert_eq!(one_way, seam(&start_turned, &links_turned, &turned));
}

#[test]
fn a_factor_is_a_fabric_that_many_times_as_stiff_to_bend() {
    let (sheet, start, links) = two_halves(5, 8, 0.0);
    // Lying level, to be held by one side: a shelf that sags as far as it is soft to bend.
    let start: Vec<Vec3> = start.iter().map(|p| Vec3::new(p.x, 0.0, p.y)).collect();
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }; 2];
    let input = input(&pieces, &start, &links);
    let times = 7.0_f32;
    let soft = stiffened(&input, &vec![1.0; start.len()]);
    let stiff = stiffened(&input, &vec![times; start.len()]);
    // The square root of the factor in every weight, nothing else.
    assert!(stiff.same_but_stiffness(&soft));
    for (a, b) in stiff.hinges.iter().zip(&soft.hinges) {
        for c in 1..4 {
            let want = b.k[c] * times.sqrt();
            assert!(
                (a.k[c] - want).abs() <= 2.0 * f32::EPSILON * want.abs(),
                "{a:?} {b:?}"
            );
        }
    }

    // The sheet clamped by one side sags: the same motion with the factor in the hinges as
    // with it in the fabric.
    let settings = Settings {
        substeps: 10,
        ramp: 1.0,
        ..Settings::default()
    };
    let run = |garment: &Garment, fabric: &Fabric| {
        let mut state = garment.state();
        // Two rows: a clamp. Held by one row it would swing down without bending.
        for i in 0..=sheet.nx {
            for j in [sheet.ny - 1, sheet.ny] {
                state.pin(sheet.index(i, j));
                state.pin(sheet.vertex_count() + sheet.index(i, j));
            }
        }
        for _ in 0..10 {
            step(&mut state, &garment.cloth(), fabric, &settings, &NoCollider);
        }
        assert!(state.is_finite());
        state
    };
    // A cloth that holds itself out for a while: a thousand times calico.
    let base = Fabric {
        bend: Fabric::TELA.bend * 1e3,
        ..Fabric::TELA
    };
    let in_the_fabric = Fabric {
        bend: base.bend * times,
        ..base
    };
    let (a, b) = (run(&stiff, &base), run(&soft, &in_the_fabric));
    let apart = |x: &mou_sim::cpu::State, y: &mou_sim::cpu::State| {
        x.pos
            .iter()
            .zip(&y.pos)
            .map(|(p, q)| p.truncate().distance(q.truncate()))
            .fold(0.0, f32::max)
    };
    let same = apart(&a, &b);
    // The check of the check: the factor does move the cloth.
    let other = apart(&a, &run(&soft, &base));
    println!("{same} mm apart with the factor in the fabric, {other} mm from the soft cloth");
    assert!(same < SAME_MOTION_TOL_MM, "{same} mm");
    assert!(other > 10.0 * SAME_MOTION_TOL_MM, "{other} mm");
}

#[test]
fn no_hinge_across_a_seam_that_starts_apart_or_along_a_cord_or_of_a_triangle_with_itself() {
    let mesh_and = |gap: f32| {
        let (sheet, start, links) = two_halves(3, 4, gap);
        (mesh_of(&sheet), start, links)
    };
    let count = |mesh: &SimMesh, start: &[Vec3], links: &[Link]| {
        let pieces = [PackPiece { mesh, piece: 0 }; 2];
        let input = input(&pieces, start, links);
        stiffened(&input, &vec![1.0; start.len()]).hinges.len() - plain(&input).hinges.len()
    };
    let (mesh, start, links) = mesh_and(SEAM_HINGE_GAP_MM);
    assert_eq!(count(&mesh, &start, &links), 2 * 4);
    let (mesh, start, links) = mesh_and(SEAM_HINGE_GAP_MM + 0.5);
    assert_eq!(count(&mesh, &start, &links), 0, "a seam that starts apart");
    // The same pairs as pieces of cord.
    let cords: Vec<Link> = links
        .iter()
        .map(|l| Link {
            rest0: 0.0,
            rest1: 5.0,
            ..*l
        })
        .collect();
    assert_eq!(count(&mesh, &start, &cords), 0, "a cord");

    // One square, the two neighbours of a corner sewn together: the two sides fold onto
    // each other and both far corners are the same vertex, or the far corner of one side
    // is an end of the other. Never a hinge with a vertex twice.
    for diagonals in [Diagonals::Alternate, Diagonals::Same] {
        let sheet = Sheet::new(1, 1, PITCH, diagonals);
        let mesh = mesh_of(&sheet);
        let pieces = [PackPiece {
            mesh: &mesh,
            piece: 0,
        }];
        let start: Vec<Vec3> = sheet
            .xy
            .iter()
            .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
            .collect();
        for corner in 0..4_u32 {
            // The two neighbours of the corner along the border.
            let (a, b) = if corner == 0 || corner == 3 {
                (1, 2)
            } else {
                (0, 3)
            };
            let legs = [Link {
                a,
                b,
                rest0: 0.0,
                rest1: 0.0,
            }];
            let garment = stiffened(&input(&pieces, &start, &legs), &[1.0; 4]);
            assert_eq!(garment.hinges.len(), 1, "{diagonals:?} corner {corner}");
        }
    }
}

/// A dart: the cloth all round its apex but for a wedge, the two legs sewn. The apex is one
/// vertex, on both legs, and the first edge of each leg is a hinge with the other.
#[test]
fn the_legs_of_a_dart_are_a_hinge_from_the_apex() {
    // The apex, then five points round it 80° apart: a wedge of 40° is missing.
    let ring = |k: u32| {
        let a = (80.0 * f64::from(k)).to_radians();
        DVec2::new(20.0 * a.cos(), 20.0 * a.sin())
    };
    let fabric: Vec<DVec2> = std::iter::once(DVec2::ZERO)
        .chain((0..5).map(ring))
        .collect();
    let mesh = SimMesh {
        rest: fabric.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: fabric.clone(),
        triangles: (1..5).map(|k| [0, k, k + 1]).collect(),
        ..SimMesh::default()
    };
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }];
    let start: Vec<Vec3> = fabric
        .iter()
        .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
        .collect();
    let legs = [Link {
        a: 1,
        b: 5,
        rest0: 0.0,
        rest1: 0.0,
    }];
    let input = input(&pieces, &start, &legs);
    let inside = plain(&input).hinges.len();
    assert_eq!(inside, 3);
    let garment = stiffened(&input, &[1.0; 6]);
    assert_eq!(garment.hinges.len(), inside + 2);
    // On the apex and the end of each leg, with the far corner of each side.
    assert_eq!(garment.hinges[inside].v, [0, 1, 2, 4]);
    assert_eq!(garment.hinges[inside + 1].v, [0, 5, 4, 2]);
    // With the wedge closed the cloth is flat there: the triangle of the second leg turned
    // by the 40° of the wedge lies beside that of the first.
    let hinge = garment.hinges[inside];
    let turn = |p: DVec2| DVec2::from_angle(40.0_f64.to_radians()).rotate(p);
    let at = [fabric[0], fabric[1], fabric[2], turn(fabric[4])];
    let q = (0..4).fold(DVec2::ZERO, |q, c| q + at[c] * f64::from(hinge.k[c]));
    assert!(q.length() < f64::from(FLAT_TOL), "{q}");
}

/// [`stiffened`] with a flounce.
fn flounced(input: &PackInput<'_>, times: &[f32], flounce: Option<Flounced>) -> Garment {
    let mut garment = Garment::new();
    let mut ws = PackWorkspace::new();
    pack_flounced(input, &Loops::new(), times, flounce, &mut ws, &mut garment).expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    garment
}

/// Two halves sewn together and a third sheet sewn on the same line, the flounce: the seam under it
/// is solved once more, after the others, and closes; on a border the links are each there once;
/// a third sheet that is not said to be a flounce is packed as any piece.
#[test]
fn the_seam_a_flounce_hangs_in_is_solved_again_and_closes() {
    let (sheet, mut start, mut links) = two_halves(4, 6, 0.0);
    let n = sheet.vertex_count();
    let first = 2 * n as u32;
    let line = links.len();
    // Off the plane, along the line.
    start.extend((0..n).map(|v| {
        let p = sheet.xy[v];
        Vec3::new(4.0 * PITCH as f32, p.y as f32, p.x as f32)
    }));
    links.extend((0..line).map(|j| Link {
        a: sheet.index(4, j) as u32,
        b: first + sheet.index(0, j) as u32,
        rest0: 0.0,
        rest1: 0.0,
    }));
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 1,
    }; 3];
    let input = input(&pieces, &start, &links);
    let times = vec![1.0; 3 * n];

    let bare = flounced(&input, &times, None);
    assert_eq!(bare.bytes().all(), stiffened(&input, &times).bytes().all());
    assert!(!bare.shared_speed);
    // A third sheet that is not a flounce is a piece as the others: the pairs its links open
    // are solved again, as any pair a later link opens.
    assert_eq!(bare.links.len(), 3 * line);
    assert!(
        bare.links[2 * line..]
            .iter()
            .all(|l| links[..line].contains(l))
    );

    let on = |in_seam| flounced(&input, &times, Some(Flounced { first, in_seam }));
    let hem = on(false);
    assert!(hem.shared_speed);
    assert_eq!(
        (&hem.links[..], &hem.link_colors[..]),
        (
            &bare.links[..2 * line],
            &bare.link_colors[..bare.link_colors.len() - 1]
        )
    );

    let garment = on(true);
    assert_eq!(garment.link_colors.len(), hem.link_colors.len() + 1);
    let again = &garment.links[2 * line..];
    assert_eq!(
        again,
        &links[..line],
        "the seam, not what sews the flounce on"
    );
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        assert_eq!(*link, links[source as usize]);
    }

    // One sweep from the flounce 1 mm away from a closed seam: it stays closed, and the flounce comes
    // nearer than it was. Without the seam again it is left open.
    let swept = |garment: &Garment| {
        let mut state = garment.state();
        for p in &mut state.pos[2 * n..] {
            p.x += 1.0;
        }
        let u = Uniforms::new(&Fabric::TELA, &Settings::default());
        mou_sim::cpu::links(&mut state, &garment.cloth(), &u);
        let widest = |links: &[Link]| {
            links
                .iter()
                .map(|l| [l.a, l.b].map(|v| state.pos[v as usize].truncate()))
                .map(|[a, b]| a.distance(b))
                .fold(0.0, f32::max)
        };
        [widest(&links[..line]), widest(&links[line..])]
    };
    let ([open, _], [seam, flounce]) = (swept(&hem), swept(&garment));
    assert!(open > 0.3, "{open}");
    assert!(seam < 1e-5, "{seam}");
    assert!(flounce < 0.5, "{flounce}");
}

/// A sheet with its inner points moved, links between random vertices (half of them seam
/// pairs that start closed), and a factor per vertex.
fn sheets() -> impl Strategy<Value = (Sheet, Vec<Link>, usize, Vec<f32>)> {
    (1..7_usize, 1..7_usize, any::<bool>(), 1..4_usize).prop_flat_map(|(nx, ny, same, copies)| {
        let n = ((nx + 1) * (ny + 1) * copies) as u32;
        let moves = proptest::collection::vec((-0.3..0.3_f64, -0.3..0.3_f64), 7);
        let links = proptest::collection::vec((0..n, 1..n, any::<bool>(), 0.0..6.0_f32), 0..40);
        let times = proptest::collection::vec(1.0..200.0_f32, n as usize);
        (moves, links, times).prop_map(move |(moves, links, times)| {
            let diagonals = if same {
                Diagonals::Same
            } else {
                Diagonals::Alternate
            };
            let mut sheet = Sheet::new(nx, ny, PITCH, diagonals);
            for v in 0..sheet.vertex_count() {
                if !sheet.on_rim(v) {
                    let (dx, dy) = moves[v % moves.len()];
                    sheet.xy[v] += DVec2::new(dx, dy) * PITCH;
                }
            }
            // `b` is never `a`: a shift of 1..n round the vertices.
            let links = links
                .into_iter()
                .map(|(a, shift, pair, rest0)| Link {
                    a,
                    b: (a + shift) % n,
                    rest0,
                    rest1: if pair { 0.0 } else { 4.0 },
                })
                .collect();
            (sheet, links, copies, times)
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Whatever the sheets, the links and the factors: a cloth the solver takes, the hinges
    /// of the pieces those of before in the same order and as many times as stiff as their
    /// two ends say, those of the seams after them on four different vertices with two on
    /// the border of a piece, weights that sum to zero, and the same bytes from buffers
    /// that held another garment.
    #[test]
    fn any_garment_is_a_cloth(
        (sheet, links, copies, times) in sheets(),
        (dirt, dirt_links, dirt_copies, dirt_times) in sheets(),
    ) {
        let mesh = mesh_of(&sheet);
        let pieces = vec![PackPiece { mesh: &mesh, piece: 3 }; copies];
        let start: Vec<Vec3> = pieces
            .iter()
            .flat_map(|p| &p.mesh.fabric)
            .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
            .collect();
        let input = input(&pieces, &start, &links);
        let before = plain(&input);
        let garment = stiffened(&input, &times);
        let inside = before.hinges.len();
        prop_assert!(garment.hinges.len() >= inside);
        for (mine, theirs) in garment.hinges.iter().zip(&before.hinges) {
            prop_assert_eq!(mine.v, theirs.v);
            let [a, b] = [mine.v[0], mine.v[1]].map(|v| f64::from(times[v as usize]));
            let s = f64::midpoint(a, b);
            for c in 1..4 {
                let want = (f64::from(theirs.k[c]) * s.sqrt()) as f32;
                prop_assert!((mine.k[c] - want).abs() <= 4.0 * f32::EPSILON * want.abs());
            }
        }
        let per = sheet.vertex_count() as u32;
        let on_rim = |v: u32| sheet.on_rim((v % per) as usize);
        for hinge in &garment.hinges {
            let sum: f32 = hinge.k.iter().sum();
            let largest = hinge.k.iter().fold(0.0_f32, |m, k| m.max(k.abs()));
            prop_assert!(sum.abs() <= SUM_TOL * largest, "{:?}", hinge);
            prop_assert!(hinge.k.iter().all(|k| k.is_finite()));
        }
        for hinge in across(&garment, inside) {
            let mut v = hinge.v;
            v.sort_unstable();
            prop_assert!(v.windows(2).all(|w| w[0] != w[1]), "{:?}", hinge);
            prop_assert!(on_rim(hinge.v[0]) && on_rim(hinge.v[1]), "{:?}", hinge);
        }
        // The seams alone make the hinges after the first: none without a pair that
        // starts closed.
        if !links.iter().any(|l| l.rest1 == 0.0 && l.rest0 <= SEAM_HINGE_GAP_MM) {
            prop_assert_eq!(garment.hinges.len(), inside);
        }

        let dirt_mesh = mesh_of(&dirt);
        let dirt_pieces = vec![PackPiece { mesh: &dirt_mesh, piece: 1 }; dirt_copies];
        let dirt_start: Vec<Vec3> = dirt_pieces
            .iter()
            .flat_map(|p| &p.mesh.fabric)
            .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
            .collect();
        let mut ws = PackWorkspace::new();
        let mut again = Garment::new();
        pack_stiffened(
            &self::input(&dirt_pieces, &dirt_start, &dirt_links),
            &Loops::new(),
            &dirt_times,
            &mut ws,
            &mut again,
        )
        .expect("a garment");
        pack_stiffened(&input, &Loops::new(), &times, &mut ws, &mut again).expect("a garment");
        prop_assert_eq!(again.bytes().all(), garment.bytes().all());

        // With the last sheet a flounce in a seam: a cloth the solver takes, the links of before in
        // their colours and at most two colours after them, of seams of the garment: those that
        // end on a cord, which the garment alone has too (there with the seams of what is now
        // the flounce), and the seam the flounce hangs in.
        let first = (copies as u32 - 1) * per;
        let with = flounced(&input, &times, Some(Flounced { first, in_seam: true }));
        let own = links.len();
        let colours = garment.link_colors.partition_point(|&end| end as usize <= own);
        prop_assert_eq!(&with.links[..own], &garment.links[..own]);
        prop_assert!(with.link_colors.starts_with(&garment.link_colors[..colours]));
        prop_assert!(garment.link_colors.len() <= colours + 1);
        prop_assert!(with.link_colors.len() <= colours + 2);
        for link in &with.links[own..] {
            prop_assert!(link.rest1 == 0.0 && link.a < first && link.b < first);
        }
        for link in &garment.links[own..] {
            prop_assert!(link.rest1 == 0.0);
        }
    }
}
