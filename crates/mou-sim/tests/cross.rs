//! The exact count of the triangles that cross (AC-T01): cases by hand, then what holds for
//! any soup of triangles (symmetric, the same after an exact translation, the same as
//! comparing every pair).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use mou_sim::cpu::Link;
use mou_sim::cross::{
    CrossWork, Crossings, EVERY, crossings, crossings_apart, triangles_cross, weld_classes,
};
use proptest::prelude::*;

type Tri = [[f32; 3]; 3];

/// The flat triangle of the cases by hand, in the plane z = 0.
const FLOOR: Tri = [[-3.0, -3.0, 0.0], [6.0, -3.0, 0.0], [-3.0, 6.0, 0.0]];

/// The triangles `tris` as a soup: positions and indices, no vertex shared.
fn soup(tris: &[Tri]) -> (Vec<[f32; 4]>, Vec<u32>) {
    let positions = tris
        .iter()
        .flatten()
        .map(|p| [p[0], p[1], p[2], 1.0])
        .collect();
    let indices = (0..3 * tris.len() as u32).collect();
    (positions, indices)
}

fn count(positions: &[[f32; 4]], indices: &[u32], weld: &[u32]) -> Crossings {
    crossings(positions, indices, weld, &mut CrossWork::new())
}

fn pair(t: Tri, u: Tri) -> u32 {
    let (positions, indices) = soup(&[t, u]);
    let n = count(&positions, &indices, &[]);
    assert_eq!(triangles_cross(t, u), n.pairs == 1);
    assert_eq!(triangles_cross(u, t), n.pairs == 1);
    n.pairs
}

#[test]
fn an_edge_through_the_interior_crosses() {
    let t = [[1.0, 1.0, -1.0], [1.0, 1.0, 1.0], [1.0, 2.0, 1.0]];
    assert_eq!(pair(t, FLOOR), 1);
    // Every edge of the other through it: the same one pair.
    let big = [[0.0, 0.0, -10.0], [0.0, 0.0, 10.0], [0.0, 20.0, 0.0]];
    let small = [[-1.0, 1.0, 0.0], [1.0, 2.0, 0.5], [-1.0, 3.0, 0.2]];
    assert_eq!(pair(big, small), 1);
    // Far away, parallel, or under it: none.
    let below = t.map(|p| [p[0], p[1], p[2] - 2.0]);
    assert_eq!(pair(below, FLOOR), 0);
    let beside = t.map(|p| [p[0] + 20.0, p[1], p[2]]);
    assert_eq!(pair(beside, FLOOR), 0);
}

#[test]
fn edge_on_a_triangle_that_only_touches_does_not_cross() {
    // An edge lying on the floor, the rest above it.
    let resting = [[1.0, 1.0, 0.0], [2.0, 1.0, 0.0], [1.0, 1.0, 3.0]];
    assert_eq!(pair(resting, FLOOR), 0);
    // Upright across the border of the floor, along it: the floor stays on one side.
    let along = [[0.0, -3.0, -1.0], [3.0, -3.0, -1.0], [1.0, -3.0, 1.0]];
    assert_eq!(pair(along, FLOOR), 0);
    // A vertex on the floor, the rest above.
    let tip = [[1.0, 1.0, 0.0], [2.0, 1.0, 2.0], [1.0, 2.0, 2.0]];
    assert_eq!(pair(tip, FLOOR), 0);
    // Edge-on and through: the upright triangle goes on below the floor.
    let through = [[1.0, 1.0, -1.0], [2.0, 1.0, 0.0], [1.0, 1.0, 3.0]];
    assert_eq!(pair(through, FLOOR), 1);
}

#[test]
fn coplanar_triangles_do_not_cross() {
    let over = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    assert_eq!(pair(over, FLOOR), 0);
    assert_eq!(pair(FLOOR, FLOOR), 0);
    // A flat (degenerate) triangle: nothing passes through it, it has no plane, but its
    // long edge goes through the floor like a needle.
    let needle = [[1.0, 1.0, -1.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]];
    assert_eq!(pair(needle, FLOOR), 1);
    let lying = [[1.0, 1.0, 0.0], [2.0, 1.0, 0.0], [3.0, 1.0, 0.0]];
    assert_eq!(pair(lying, FLOOR), 0);
}

/// A fan of four triangles round `(1, 1, 0)`, its ring at `ring`.
fn fan(ring: [[f32; 3]; 4]) -> Vec<Tri> {
    let v = [1.0, 1.0, 0.0];
    (0..4).map(|k| [v, ring[k], ring[(k + 1) % 4]]).collect()
}

#[test]
fn a_sheet_through_a_vertex() {
    // The tilted plane z = x + y − 2 through the vertex: the ring edges that go from above
    // to below pass through the floor, two triangles of the fan.
    let mut tris = fan([
        [2.0, 1.0, 1.0],
        [1.0, 2.0, 1.0],
        [0.0, 1.0, -1.0],
        [1.0, 0.0, -1.0],
    ]);
    tris.push(FLOOR);
    let (positions, indices) = soup(&tris);
    let n = count(&positions, &indices, &[]);
    assert_eq!(n.pairs, 2);
    assert_eq!(n.first, Some([1, 4]));
    // A cone with its tip on the floor only touches it.
    let mut tris = fan([
        [2.0, 1.0, 1.0],
        [1.0, 2.0, 1.0],
        [0.0, 1.0, 1.0],
        [1.0, 0.0, 1.0],
    ]);
    tris.push(FLOOR);
    let (positions, indices) = soup(&tris);
    assert_eq!(count(&positions, &indices, &[]).pairs, 0);
    // Declared limit: the plane z = x − 1 meets the floor only along edges of the fan
    // (x = 1): no edge passes through an interior, nothing is counted.
    let mut tris = fan([
        [2.0, 1.0, 1.0],
        [1.0, 2.0, 0.0],
        [0.0, 1.0, -1.0],
        [1.0, 0.0, 0.0],
    ]);
    tris.push(FLOOR);
    let (positions, indices) = soup(&tris);
    assert_eq!(count(&positions, &indices, &[]).pairs, 0);
}

#[test]
fn welded_and_shared_vertices_are_left_out() {
    let t = [[1.0, 1.0, -1.0], [1.0, 1.0, 1.0], [1.0, 2.0, 1.0]];
    let (positions, indices) = soup(&[t, FLOOR]);
    assert_eq!(count(&positions, &indices, &[]).pairs, 1);
    // A seam pair (final rest 0) between vertex 2 and vertex 5: left out.
    let seam = Link {
        a: 2,
        b: 5,
        rest0: 9.0,
        rest1: 0.0,
    };
    let mut weld = Vec::new();
    weld_classes(positions.len(), &[seam], &mut weld);
    assert_eq!(weld, [0, 1, 2, 3, 4, 2]);
    assert_eq!(count(&positions, &indices, &weld).pairs, 0);
    // A cord does not weld.
    let cord = Link { rest1: 4.0, ..seam };
    weld_classes(positions.len(), &[cord], &mut weld);
    assert_eq!(count(&positions, &indices, &weld).pairs, 1);
    // Sharing a vertex: the same as welded.
    let indices = [0, 1, 2, 3, 4, 2];
    assert_eq!(count(&positions, &indices, &[]).pairs, 0);
}

#[test]
fn weld_classes_close_chains_and_take_the_lowest() {
    let link = |a, b, rest1| Link {
        a,
        b,
        rest0: 1.0,
        rest1,
    };
    let mut weld = vec![7; 3];
    weld_classes(
        8,
        &[
            link(6, 3, 0.0),
            link(3, 5, 0.0),
            link(5, 1, 0.0),
            link(2, 4, 1.0),
            link(7, 9, 0.0),
        ],
        &mut weld,
    );
    assert_eq!(weld, [0, 1, 2, 1, 4, 1, 1, 7]);
}

#[test]
fn not_finite_triangles_are_left_out() {
    let t = [[1.0, 1.0, -1.0], [1.0, 1.0, 1.0], [1.0, 2.0, 1.0]];
    let lost = [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let (positions, indices) = soup(&[t, lost, FLOOR]);
    let n = count(&positions, &indices, &[]);
    assert_eq!(
        n,
        Crossings {
            pairs: 1,
            first: Some([0, 2])
        }
    );
}

#[test]
fn a_large_triangle_among_small_ones() {
    // A thousand small triangles across a large one, one tenth of them through it.
    let mut tris = vec![[
        [-500.0, -500.0, 0.0],
        [2000.0, -500.0, 0.0],
        [-500.0, 2000.0, 0.0],
    ]];
    for k in 0..1000 {
        let (x, y) = ((k % 40) as f32 * 10.0, (k / 40) as f32 * 10.0);
        let z = if k % 10 == 0 { -1.0 } else { 0.5 };
        tris.push([[x, y, z], [x + 2.0, y, 1.0], [x, y + 2.0, 1.0]]);
    }
    let (positions, indices) = soup(&tris);
    let n = count(&positions, &indices, &[]);
    assert_eq!(n.pairs, 100);
    assert_eq!(n.first, Some([0, 1]));
    assert_eq!(n, brute(&positions, &indices, &[]));
}

/// Every pair compared, with the same rule of the welded classes.
fn brute(positions: &[[f32; 4]], indices: &[u32], weld: &[u32]) -> Crossings {
    brute_apart(positions, indices, weld, &[])
}

/// Every pair of two groups, or with a triangle of the group [`EVERY`], compared; with no
/// groups, every pair.
fn brute_apart(positions: &[[f32; 4]], indices: &[u32], weld: &[u32], group: &[u32]) -> Crossings {
    let class = |v: u32| if weld.is_empty() { v } else { weld[v as usize] };
    let corners = |t: usize| -> Tri {
        [0, 1, 2].map(|k| {
            let p = positions[indices[3 * t + k] as usize];
            [p[0], p[1], p[2]]
        })
    };
    let n = indices.len() / 3;
    let mut out = Crossings::default();
    for t in 0..n {
        let finite_t = corners(t).iter().flatten().all(|x| x.is_finite());
        for u in t + 1..n {
            let finite_u = corners(u).iter().flatten().all(|x| x.is_finite());
            if !group.is_empty() && group[t] == group[u] && group[t] != EVERY {
                continue;
            }
            let welded = (0..3)
                .any(|a| (0..3).any(|b| class(indices[3 * t + a]) == class(indices[3 * u + b])));
            if finite_t && finite_u && !welded && triangles_cross(corners(t), corners(u)) {
                out.pairs += 1;
                out.first.get_or_insert([t as u32, u as u32]);
            }
        }
    }
    out
}

/// Triangles of a pool of vertices on a lattice of eighths (exact in `f32`, and often
/// coplanar, on one line or on one point: the degenerate cases come by themselves), with
/// some of the pool welded by seams.
fn garment() -> impl Strategy<Value = (Vec<[f32; 4]>, Vec<u32>, Vec<u32>)> {
    (20_usize..200).prop_flat_map(|vertices| {
        let coord = (0_i32..96).prop_map(|k| k as f32 / 8.0);
        let point = [coord.clone(), coord.clone(), coord].prop_map(|[x, y, z]| [x, y, z, 1.0]);
        let v = 0..vertices as u32;
        (
            prop::collection::vec(point, vertices),
            // 142 triangles: 10,011 pairs.
            prop::collection::vec(v.clone(), 3 * 142),
            prop::collection::vec((v.clone(), v, any::<bool>()), 0..20),
        )
            .prop_map(move |(positions, indices, seams)| {
                let links: Vec<Link> = seams
                    .iter()
                    .map(|&(a, b, cord)| Link {
                        a,
                        b,
                        rest0: 5.0,
                        rest1: if cord { 2.0 } else { 0.0 },
                    })
                    .collect();
                let mut weld = Vec::new();
                weld_classes(vertices, &links, &mut weld);
                (positions, indices, weld)
            })
    })
}

fn tri() -> impl Strategy<Value = Tri> {
    let coord = (-16_i32..16).prop_map(|k| k as f32 / 4.0);
    let point = [coord.clone(), coord.clone(), coord];
    [point.clone(), point.clone(), point]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_grid_finds_what_every_pair_finds((positions, indices, weld) in garment()) {
        let mut work = CrossWork::new();
        let grid = crossings(&positions, &indices, &weld, &mut work);
        prop_assert_eq!(grid, brute(&positions, &indices, &weld));
        // The work buffers do not change the answer.
        prop_assert_eq!(crossings(&positions, &indices, &weld, &mut work), grid);
    }

    #[test]
    fn between_groups_the_grid_finds_what_every_pair_of_two_groups_finds(
        (positions, indices, weld) in garment(),
        cuts in prop::collection::vec(0_usize..142, 0..5),
        every in prop::collection::vec(0_usize..142, 0..6),
    ) {
        // Groups of triangles one after the other, as the pieces of a garment are, and a
        // few triangles compared with all.
        let mut group: Vec<u32> = (0..142)
            .map(|t| cuts.iter().filter(|&&c| c <= t).count() as u32)
            .collect();
        for &t in &every {
            group[t] = EVERY;
        }
        let mut work = CrossWork::new();
        let grid = crossings_apart(&positions, &indices, &weld, &group, &mut work);
        prop_assert_eq!(grid, brute_apart(&positions, &indices, &weld, &group));
        // One group each: every pair. All in the group of all: every pair too.
        let each: Vec<u32> = (0..142).collect();
        let all = crossings(&positions, &indices, &weld, &mut work);
        prop_assert_eq!(crossings_apart(&positions, &indices, &weld, &each, &mut work), all);
        prop_assert_eq!(crossings_apart(&positions, &indices, &weld, &[EVERY; 142], &mut work), all);
        // One group: nothing is compared.
        let none = crossings_apart(&positions, &indices, &weld, &[0; 142], &mut work);
        prop_assert_eq!(none, Crossings::default());
    }

    #[test]
    fn an_exact_translation_changes_nothing(
        (positions, indices, weld) in garment(),
        shift in [-4096_i32..4096, -4096_i32..4096, -4096_i32..4096],
    ) {
        let before = count(&positions, &indices, &weld);
        let moved: Vec<[f32; 4]> = positions
            .iter()
            .map(|p| [p[0] + shift[0] as f32, p[1] + shift[1] as f32, p[2] + shift[2] as f32, p[3]])
            .collect();
        prop_assert_eq!(count(&moved, &indices, &weld), before);
    }

    #[test]
    fn the_order_of_the_triangles_changes_nothing(
        (positions, indices, weld) in garment(),
        roll in 0_usize..142,
    ) {
        let before = count(&positions, &indices, &weld);
        // Triangles rolled by `roll`, each with its corners turned and the last ones flipped.
        let mut turned = Vec::with_capacity(indices.len());
        for t in 0..142 {
            let s = &indices[3 * ((t + roll) % 142)..][..3];
            turned.extend_from_slice(&if t % 2 == 0 { [s[1], s[2], s[0]] } else { [s[0], s[2], s[1]] });
        }
        prop_assert_eq!(count(&positions, &turned, &weld).pairs, before.pairs);
    }

    #[test]
    fn crossing_is_symmetric(t in tri(), u in tri()) {
        let both = triangles_cross(t, u);
        prop_assert_eq!(triangles_cross(u, t), both);
        let turned = [t[1], t[2], t[0]];
        let flipped = [u[0], u[2], u[1]];
        prop_assert_eq!(triangles_cross(turned, flipped), both);
        prop_assert_eq!(triangles_cross(flipped, turned), both);
    }
}
