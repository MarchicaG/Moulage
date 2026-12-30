//! The colours of the constraints (M4-T06): no vertex twice in a colour whatever the
//! constraints, every constraint in one colour, the order documented in `color.rs`, few
//! colours on a lattice and on the mesh of a piece, the same answer every time, and the same
//! as the stand-in of the reference solver.

#![allow(clippy::cast_possible_truncation)]

mod cpu_common;
#[allow(dead_code)]
mod mesh_common;

use cpu_common::{Diagonals, Sheet};
use glam::DVec2;
use mou_sim::color::{
    ColorError, ColorOrder, Coloring, MAX_COLORS, NO_TWIN, ROUNDS_COMPACT, ROUNDS_NONE,
    reverse_groups,
};
use mou_sim::cpu::greedy_colors;
use mou_sim::mesh::{self, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece};
use proptest::prelude::*;

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

/// The most colours the triangles of a lattice or of a piece may take: the criterion of the
/// plan.
const COLORS_MAX: usize = 12;

/// What a colouring must be for `vertices`: every constraint once, no vertex twice in a
/// colour, the constraints of a colour in the order given.
fn check(coloring: &Coloring, vertex_count: usize, stride: usize, vertices: &[u32]) {
    let count = vertices.len() / stride;
    let (order, offsets) = (coloring.order(), coloring.offsets());
    assert_eq!(order.len(), count);
    assert_eq!(offsets.first(), Some(&0));
    assert_eq!(offsets.last().map(|&e| e as usize), Some(count));
    assert_eq!(offsets.len(), coloring.colors() + 1);
    let mut seen = vec![false; count];
    for &k in order {
        assert!(!std::mem::replace(&mut seen[k as usize], true), "{k} twice");
    }
    let mut stamp = vec![usize::MAX; vertex_count];
    for c in 0..coloring.colors() {
        let group = coloring.color_group(c);
        assert!(!group.is_empty(), "colour {c} is empty");
        assert!(
            group.windows(2).all(|w| w[0] < w[1]),
            "colour {c} out of order"
        );
        for &k in group {
            for &v in &vertices[stride * k as usize..stride * (k as usize + 1)] {
                let before = std::mem::replace(&mut stamp[v as usize], c);
                assert_ne!(before, c, "vertex {v} twice in colour {c}");
            }
        }
    }
    assert_eq!(coloring.color_group(coloring.colors()), &[] as &[u32]);
}

/// The colour of every constraint, from the groups.
fn color_of(coloring: &Coloring) -> Vec<usize> {
    let mut of = vec![0; coloring.order().len()];
    for c in 0..coloring.colors() {
        for &k in coloring.color_group(c) {
            of[k as usize] = c;
        }
    }
    of
}

/// Constraints of `stride` distinct vertices among `vertex_count`.
fn constraints(stride: usize) -> impl Strategy<Value = (usize, Vec<u32>)> {
    (stride..40_usize).prop_flat_map(move |n| {
        let one =
            proptest::sample::subsequence((0..n as u32).collect::<Vec<_>>(), stride).prop_shuffle();
        (
            Just(n),
            proptest::collection::vec(one, 0..60).prop_map(|c| c.concat()),
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Triangles and links in any order: a colouring, the same from a colouring that has
    /// held something else, the same as the stand-in of T05, and the descending order is the
    /// same partition backwards.
    #[test]
    fn no_vertex_twice_in_a_colour(
        (n3, tris) in constraints(3),
        (n2, links) in constraints(2),
    ) {
        let mut coloring = Coloring::new();
        let mut dirty = Coloring::new();
        for (n, stride, vertices, other) in [(n3, 3, &tris, &links), (n2, 2, &links, &tris)] {
            coloring.color(n, stride, vertices, ColorOrder::Ascending, ROUNDS_NONE).expect("few colours");
            check(&coloring, n, stride, vertices);

            // First fit: a constraint of colour c has a vertex in an earlier constraint of
            // every colour below c.
            let of = color_of(&coloring);
            for (k, &c) in of.iter().enumerate() {
                let mine = &vertices[stride * k..stride * (k + 1)];
                for below in 0..c {
                    let blocked = (0..k).any(|j| {
                        of[j] == below
                            && vertices[stride * j..stride * (j + 1)].iter().any(|v| mine.contains(v))
                    });
                    prop_assert!(blocked, "constraint {k} could have had colour {below}");
                }
            }

            let (order, offsets) = greedy_colors(n, stride, vertices).expect("few colours");
            prop_assert_eq!(coloring.order(), &order[..]);
            if order.is_empty() {
                prop_assert_eq!(coloring.offsets(), &[0][..]);
            } else {
                prop_assert_eq!(coloring.offsets(), &offsets[..]);
            }

            // Whatever the colouring held before.
            let other_n = if stride == 3 { n2 } else { n3 };
            dirty.color(other_n, 5 - stride, other, ColorOrder::Descending, ROUNDS_NONE).expect("few colours");
            dirty.color(n, stride, vertices, ColorOrder::Ascending, ROUNDS_NONE).expect("few colours");
            prop_assert_eq!(dirty.order(), coloring.order());
            prop_assert_eq!(dirty.offsets(), coloring.offsets());

            // Rounds of iterated greedy: a colouring still, never with more colours, the
            // same from a colouring that held something else.
            let mut fewest = coloring.colors();
            for rounds in 1..=3 {
                dirty.color(n, stride, vertices, ColorOrder::Ascending, rounds).expect("few colours");
                check(&dirty, n, stride, vertices);
                prop_assert!(dirty.colors() <= fewest, "round {} added a colour", rounds);
                fewest = dirty.colors();
                let mut fresh = Coloring::new();
                fresh.color(n, stride, vertices, ColorOrder::Ascending, rounds).expect("few colours");
                prop_assert_eq!(fresh.order(), dirty.order());
                prop_assert_eq!(fresh.offsets(), dirty.offsets());
            }

            // Descending: the same groups, the last first.
            dirty.color(n, stride, vertices, ColorOrder::Descending, ROUNDS_NONE).expect("few colours");
            check(&dirty, n, stride, vertices);
            prop_assert_eq!(dirty.colors(), coloring.colors());
            for c in 0..coloring.colors() {
                prop_assert_eq!(dirty.color_group(coloring.colors() - 1 - c), coloring.color_group(c));
            }
            let (mut order, mut offsets) = (vec![7], vec![7, 7]);
            reverse_groups(coloring.order(), coloring.offsets(), &mut order, &mut offsets);
            prop_assert_eq!(&order[..], dirty.order());
            prop_assert_eq!(&offsets[..], dirty.offsets());
            let (mut back, mut back_offsets) = (Vec::new(), Vec::new());
            reverse_groups(&order, &offsets, &mut back, &mut back_offsets);
            prop_assert_eq!(&back[..], coloring.order());
            prop_assert_eq!(&back_offsets[..], coloring.offsets());
        }
    }
}

fn colors_of(vertex_count: usize, tris: &[u32]) -> (usize, Vec<usize>) {
    colors_after(vertex_count, tris, ROUNDS_NONE)
}

fn colors_after(vertex_count: usize, tris: &[u32], rounds: u32) -> (usize, Vec<usize>) {
    let mut coloring = Coloring::new();
    coloring
        .color(vertex_count, 3, tris, ColorOrder::Ascending, rounds)
        .expect("few colours");
    check(&coloring, vertex_count, 3, tris);
    let sizes = (0..coloring.colors())
        .map(|c| coloring.color_group(c).len())
        .collect();
    (coloring.colors(), sizes)
}

/// On a lattice first fit is as good as a colouring can be: a vertex in `d` triangles needs
/// `d` colours, 6 with the squares all cut the same way and 8 on a chequerboard.
#[test]
fn a_lattice_takes_as_many_colours_as_its_busiest_vertex() {
    for (nx, ny) in [(1, 1), (2, 2), (3, 7), (20, 55), (160, 80)] {
        for (diagonals, most) in [(Diagonals::Same, 6), (Diagonals::Alternate, 8)] {
            let sheet = Sheet::new(nx, ny, 10.0, diagonals);
            let (colors, sizes) = colors_of(sheet.vertex_count(), &sheet.tris);
            println!("{nx}×{ny} {diagonals:?}: {colors} colours, {sizes:?}");
            assert!(
                colors <= most + 1 && colors <= COLORS_MAX,
                "{nx}×{ny} {diagonals:?}: {colors} colours, {sizes:?}"
            );
            if nx > 1 && ny > 1 {
                assert!(colors >= most, "{nx}×{ny} {diagonals:?}: {sizes:?}");
            }
        }
    }
}

/// A waving outline of about `across` mm in four stretches.
fn blob(across: f64, waves: f64) -> mou_pattern::outline::PatternPiece {
    let n = 1200_u32;
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(n);
        let r = 0.5 * across * (1.0 + 0.1 * (waves * a).sin());
        DVec2::new(r * a.cos() + across, -r * a.sin() + across)
    };
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * n / 4..(q + 1) * n / 4).map(point).collect())
        .collect();
    mesh_common::outline(&stretches)
}

/// The mesh of a piece (lattice inside, a band of free triangles at the border, refined):
/// within the criterion of the plan with either cut of the squares, on the fold and as a
/// mirrored copy. Prints what it measures (`--nocapture`).
#[test]
fn the_mesh_of_a_piece_takes_few_colours() {
    let mut ws = MeshWorkspace::new();
    let (mut mesh, mut copy) = (SimMesh::new(), SimMesh::new());
    for (across, waves) in [(90.0, 3.0), (400.0, 5.0), (760.0, 7.0)] {
        let piece = blob(across, waves);
        let counts: Vec<u32> = piece
            .edges
            .iter()
            .map(|e| mesh::segments(e.len_mm, STEP_MM))
            .collect();
        for diagonals in [mesh::Diagonals::Same, mesh::Diagonals::Alternate] {
            let input = MeshInput {
                piece: &piece,
                counts: &counts,
                centre: &[],
                grain: GRAIN_UP,
                step_mm: STEP_MM,
                diagonals,
            };
            mesh_piece(&input, &mut ws, &mut mesh).expect("a mesh");
            mesh.write_mirrored(&mut copy);
            for (what, m) in [("piece", &mesh), ("copy", &copy)] {
                let tris: Vec<u32> = m.triangles.iter().flatten().copied().collect();
                let (colors, sizes) = colors_of(m.rest.len(), &tris);
                println!(
                    "{across} mm {diagonals:?} {what}: {} vertices, {colors} colours {sizes:?}",
                    m.rest.len()
                );
                assert!(
                    colors <= COLORS_MAX,
                    "{across} {diagonals:?} {what}: {colors}"
                );
                let (compact, sizes) = colors_after(m.rest.len(), &tris, ROUNDS_COMPACT);
                println!("  after {ROUNDS_COMPACT} rounds: {compact} colours {sizes:?}");
                assert!(
                    compact <= colors,
                    "{across} {diagonals:?} {what}: {compact}"
                );
            }
        }
    }
}

#[test]
fn what_cannot_be_coloured_is_refused_and_leaves_nothing() {
    let mut coloring = Coloring::new();
    let asc = ColorOrder::Ascending;
    coloring
        .color(4, 3, &[0, 1, 2, 1, 2, 3], asc, ROUNDS_NONE)
        .expect("two triangles");
    assert_eq!(coloring.colors(), 2);
    let refused = [
        (
            coloring.color(4, 3, &[0, 1, 2, 3], asc, ROUNDS_NONE),
            ColorError::Length,
        ),
        (
            coloring.color(4, 3, &[0, 1, 2, 1, 2, 4], asc, ROUNDS_NONE),
            ColorError::Index { constraint: 1 },
        ),
        (
            coloring.color(4, 2, &[0, 1, 2, 2], asc, ROUNDS_NONE),
            ColorError::Repeated { constraint: 1 },
        ),
    ];
    for (done, why) in refused {
        assert_eq!(done, Err(why));
    }
    assert_eq!((coloring.colors(), coloring.order().len()), (0, 0));
    assert_eq!(coloring.offsets(), &[0]);

    // A fan of links round one vertex: one colour each, and one too many.
    let fan = |n: u32| -> Vec<u32> { (1..=n).flat_map(|k| [0, k]).collect() };
    let most = MAX_COLORS as u32;
    coloring
        .color(100, 2, &fan(most), asc, ROUNDS_NONE)
        .expect("64 colours");
    assert_eq!(coloring.colors(), MAX_COLORS);
    assert_eq!(
        coloring.color(100, 2, &fan(most + 1), asc, ROUNDS_NONE),
        Err(ColorError::TooManyColors { constraint: most })
    );
    assert_eq!(coloring.colors(), 0);

    // Nothing to colour is no colour.
    coloring
        .color(0, 3, &[], asc, ROUNDS_NONE)
        .expect("nothing");
    assert_eq!((coloring.colors(), coloring.offsets()), (0, &[0][..]));
    let (mut order, mut offsets) = (vec![1], vec![1]);
    reverse_groups(&[0, 1], &[0, 3], &mut order, &mut offsets);
    assert_eq!((order.len(), &offsets[..]), (0, &[0][..]));
}

/// A sheet and its mirror image, triangle `t` and `count + t`, joined along the first column of
/// vertices if `on_fold`: the triangles, their twins, how many vertices.
fn folded(cols: usize, rows: usize, on_fold: bool) -> (Vec<u32>, Vec<u32>, usize) {
    let at = |c: usize, r: usize| (r * (cols + 1) + c) as u32;
    let mut half = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let [a, b] = [at(c, r), at(c + 1, r)];
            let [d, e] = [at(c, r + 1), at(c + 1, r + 1)];
            half.extend(if (r + c) % 2 == 0 {
                [a, b, e, a, e, d]
            } else {
                [a, b, d, b, e, d]
            });
        }
    }
    let n = ((cols + 1) * (rows + 1)) as u32;
    let image = |v: u32| {
        let fold = on_fold && v.is_multiple_of(cols as u32 + 1);
        if fold { v } else { n + v }
    };
    let count = (half.len() / 3) as u32;
    let mut all = half.clone();
    for t in half.as_chunks::<3>().0 {
        all.extend([image(t[0]), image(t[2]), image(t[1])]);
    }
    let twins = (count..2 * count).chain(0..count).collect();
    (all, twins, 2 * n as usize)
}

proptest! {
    /// Twins that share no vertex have one colour, those on the fold have two and take turns at
    /// going first; and it is a colouring, within the colours of the plan. (On sheets of 1 to 39
    /// squares a side cut like a chessboard, 8 colours without twins are 8 to 11 with them.)
    #[test]
    fn twins_have_the_same_colour(cols in 1_usize..12, rows in 1_usize..12, on_fold: bool) {
        let (tris, twins, n) = folded(cols, rows, on_fold);
        let mut plain = Coloring::new();
        plain.color(n, 3, &tris, ColorOrder::Ascending, ROUNDS_NONE).expect("few colours");
        let mut paired = Coloring::new();
        paired
            .color_twinned(n, 3, &tris, &twins, ColorOrder::Ascending, ROUNDS_NONE)
            .expect("few colours");
        check(&paired, n, 3, &tris);
        prop_assert!(paired.colors() <= COLORS_MAX);
        let mut colour = vec![0; twins.len()];
        for c in 0..paired.colors() {
            for &t in paired.color_group(c) {
                colour[t as usize] = c;
            }
        }
        let of = |t: usize| &tris[3 * t..3 * t + 3];
        let mut ahead = 0_i32;
        for t in 0..twins.len() / 2 {
            let twin = twins[t] as usize;
            if of(t).iter().any(|v| of(twin).contains(v)) {
                prop_assert_ne!(colour[t], colour[twin]);
                ahead += if colour[t] < colour[twin] { 1 } else { -1 };
            } else {
                prop_assert_eq!(colour[t], colour[twin]);
            }
        }
        // As many times one as the other, but where a neighbour had the lower colour already.
        prop_assert!(ahead.unsigned_abs() as usize <= rows + 1, "{} of {} rows", ahead, rows);
    }

    /// A table of twins that is no table of twins: still a colouring.
    #[test]
    fn a_wrong_table_of_twins_does_no_harm(
        cols in 1_usize..6,
        rows in 1_usize..6,
        wrong in prop::collection::vec(any::<u32>().prop_map(|t| t % 90), 0..90),
    ) {
        let (tris, _, n) = folded(cols, rows, true);
        let mut paired = Coloring::new();
        paired
            .color_twinned(n, 3, &tris, &wrong, ColorOrder::Ascending, ROUNDS_COMPACT)
            .expect("few colours");
        check(&paired, n, 3, &tris);
    }
}

#[test]
fn without_twins_it_is_first_fit() {
    let (tris, _, n) = folded(7, 5, true);
    let (mut a, mut b) = (Coloring::new(), Coloring::new());
    a.color(n, 3, &tris, ColorOrder::Ascending, ROUNDS_NONE)
        .expect("few colours");
    b.color_twinned(
        n,
        3,
        &tris,
        &vec![NO_TWIN; tris.len() / 3],
        ColorOrder::Ascending,
        ROUNDS_NONE,
    )
    .expect("few colours");
    assert_eq!((a.order(), a.offsets()), (b.order(), b.offsets()));
}
