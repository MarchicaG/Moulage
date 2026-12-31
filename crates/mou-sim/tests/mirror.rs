//! A garment that starts as its own mirror image falls as one (`mou_sim::mirror`): the twins of
//! its vertices are found from the pose, all or none, and the pass of the mirror
//! (`mou_sim::cpu::mirror`) leaves every vertex the image of its twin.
#![allow(clippy::float_cmp)] // the middle, a pin and an image to the bit are exact

use std::collections::BTreeSet;

use glam::{Vec3, Vec4, Vec4Swizzles};
use mou_sim::cpu::{State, mirror};
use mou_sim::mirror::{ALONE, FLIP, START_MM, TwinWork, twins};
use mou_sim::pack::RestVertex;
use proptest::prelude::*;

/// The lattice the vertices are on, mm.
const STEP_MM: f32 = 7.3;

/// A cell of the lattice: how far from the middle (0 is on it), how high, how far back.
type Cell = (u8, u8, u8);

fn place((i, j, k): Cell, deep: f32) -> Vec3 {
    Vec3::new(f32::from(i), f32::from(j), f32::from(k)) * STEP_MM + Vec3::new(0.0, 900.0, deep)
}

/// A garment of three pieces: one cut on the fold and the two copies of one cut twice, which
/// meet the first where a cell is in both (a seam). With what the twins must be.
#[derive(Clone, Debug)]
struct Made {
    positions: Vec<[f32; 4]>,
    vertex_base: Vec<u32>,
    indices: Vec<u32>,
    rest: Vec<RestVertex>,
    twin: Vec<u32>,
}

impl Made {
    /// `fold` are the cells of the half of the piece on the fold, `pair` those of the first
    /// copy of the other; the first `seam` of `pair` lie on vertices of the piece on the fold
    /// too. `turn` shuffles the second copy, `corners` are triangles in each piece.
    fn of(
        fold: &BTreeSet<Cell>,
        pair: &BTreeSet<Cell>,
        seam: usize,
        turn: usize,
        corners: &[(usize, usize, usize)],
    ) -> Self {
        let mut made = Self {
            positions: Vec::new(),
            vertex_base: vec![0],
            indices: Vec::new(),
            rest: Vec::new(),
            twin: Vec::new(),
        };
        // The copies are far behind the piece on the fold, but for the seam.
        let behind = 20.0 * STEP_MM;
        let sewn: Vec<Cell> = pair.iter().copied().take(seam).collect();

        // The piece on the fold: every cell, and its image unless it is on the middle.
        let on_fold = fold.iter().map(|&cell| place(cell, 0.0));
        let at_seam = sewn.iter().map(|&cell| place(cell, behind));
        for p in on_fold.chain(at_seam) {
            let v = made.push(p, 0, [p.x, p.y + 0.3 * p.z]);
            if p.x == 0.0 {
                made.twin.push(v);
            } else {
                made.push(p * FLIP, 0, [-p.x, p.y + 0.3 * p.z]);
                made.twin.extend([v + 1, v]);
            }
        }
        made.vertex_base.push(made.count());

        // The first copy, then the second in another order: where on the paper is another
        // matter, the lengths are the same.
        let first = made.count();
        let n = u32::try_from(pair.len()).expect("few cells");
        let turn = u32::try_from(turn).expect("small") % n;
        for &cell in pair {
            let p = place(cell, behind);
            made.push(p, 1, [p.x, p.y + 0.3 * p.z]);
        }
        made.vertex_base.push(made.count());
        for k in 0..n {
            let from = (k + turn) % n;
            let p = Vec3::from_slice(&made.positions[(first + from) as usize][..3]);
            made.push(p * FLIP, 2, [300.0 - p.x, p.y + 0.3 * p.z]);
        }
        made.vertex_base.push(made.count());
        made.twin
            .extend((0..n).map(|k| first + n + (k + n - turn) % n));
        made.twin.extend((0..n).map(|k| first + (k + turn) % n));

        for piece in 0..3 {
            let (base, end) = (made.vertex_base[piece], made.vertex_base[piece + 1]);
            let len = (end - base) as usize;
            for &(a, b, c) in corners {
                let corner = |k: usize| base + u32::try_from(k % len).expect("few vertices");
                made.indices.extend([corner(a), corner(b), corner(c)]);
            }
        }
        made
    }

    fn count(&self) -> u32 {
        u32::try_from(self.positions.len()).expect("few vertices")
    }

    fn push(&mut self, p: Vec3, piece: u32, uv: [f32; 2]) -> u32 {
        let v = self.count();
        self.positions.push([p.x, p.y, p.z, 1.0]);
        self.rest.push(RestVertex {
            uv,
            piece,
            twin: 77,
        });
        v
    }

    fn twins(&mut self, work: &mut TwinWork) -> bool {
        twins(
            &self.positions,
            &self.vertex_base,
            &self.indices,
            &mut self.rest,
            work,
        )
    }

    fn alone(&self) -> bool {
        self.rest.iter().all(|vertex| vertex.twin == ALONE)
    }
}

fn made() -> impl Strategy<Value = Made> {
    let cell = |from: u8| (from..6_u8, 0..6_u8, 0..6_u8);
    (
        prop::collection::btree_set(cell(0), 1..14),
        // One of the copy at least is off the middle, or the copy would be its own image.
        prop::collection::btree_set(cell(0), 3..14).prop_filter("a copy off the middle", |cells| {
            cells.iter().any(|c| c.0 > 0)
        }),
        0..3_usize,
        0..14_usize,
        prop::collection::vec((0..40_usize, 0..40_usize, 0..40_usize), 0..8),
    )
        .prop_map(|(fold, pair, seam, turn, corners)| Made::of(&fold, &pair, seam, turn, &corners))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Every vertex has its twin, the one that starts at its image in the piece its own faces:
    /// itself on the fold, the other copy for a piece cut twice, also where the pieces meet.
    #[test]
    fn a_garment_that_is_its_own_image_has_its_twins(mut made in made()) {
        let mut work = TwinWork::default();
        prop_assert!(made.twins(&mut work));
        for (v, (vertex, &twin)) in made.rest.iter().zip(&made.twin).enumerate() {
            prop_assert_eq!(vertex.twin, twin + 1, "vertex {}", v);
            let image = Vec3::from_slice(&made.positions[v][..3]) * FLIP;
            let there = Vec3::from_slice(&made.positions[twin as usize][..3]);
            prop_assert!(image.distance(there) <= START_MM);
            prop_assert_eq!(made.twin[twin as usize] as usize, v);
        }
        // The scratch of another garment changes nothing.
        let first = made.rest.clone();
        prop_assert!(made.twins(&mut work));
        prop_assert_eq!(&made.rest, &first);
    }

    /// One vertex off its place across the body and no vertex has a twin: all or none.
    #[test]
    fn a_vertex_off_its_place_and_nobody_has_a_twin(
        mut made in made(),
        which in 0..1000_usize,
        off in 3.0 * START_MM..3.0_f32,
        left in any::<bool>(),
    ) {
        let v = which % made.positions.len();
        made.positions[v][0] += if left { -off } else { off };
        prop_assert!(!made.twins(&mut TwinWork::default()));
        prop_assert!(made.alone());
    }

    /// A copy cut differently on the paper hangs differently, and must: no twins.
    #[test]
    fn a_side_of_another_length_on_the_paper_and_nobody_has_a_twin(
        mut made in made(),
        which in 0..1000_usize,
    ) {
        // A triangle of the first copy with the vertex whose paper is moved.
        let (base, end) = (made.vertex_base[1], made.vertex_base[2]);
        let len = (end - base) as usize;
        let corner = |k: usize| base + u32::try_from((which + k) % len).expect("few vertices");
        made.indices.extend([corner(0), corner(1), corner(2)]);
        prop_assert!(made.twins(&mut TwinWork::default()));
        // Across the grain by 5 mm: no side from it keeps its length within
        // `mou_sim::mirror::PAPER_MM`, for the others are whole steps of the lattice away.
        made.rest[corner(0) as usize].uv[0] += 5.0;
        prop_assert!(!made.twins(&mut TwinWork::default()));
        prop_assert!(made.alone());
    }

    /// The pass leaves a vertex and its twin the image of each other, to the bit, a vertex on
    /// the fold on the middle; done again it changes nothing; who has no twin and who is pinned
    /// stays; the mean of a pair up and back is kept and the energy of its motion never grows.
    #[test]
    fn the_pass_leaves_the_two_halves_the_image_of_each_other(
        cloud in prop::collection::vec(
            ((-500.0..500.0_f32, 0.0..1800.0_f32, -300.0..300.0_f32),
             (-900.0..900.0_f32, -900.0..900.0_f32, -900.0..900.0_f32),
             0..4_u8),
            1..40,
        ),
        pairing in any::<u64>(),
    ) {
        let n = cloud.len();
        let places: Vec<Vec3> = cloud.iter().map(|&((x, y, z), _, _)| Vec3::new(x, y, z)).collect();
        // One in four is pinned.
        let weights: Vec<f32> = cloud.iter().map(|&(_, _, w)| f32::from(w.min(1))).collect();
        let mut state = State::new(&places, &weights);
        for (vel, &(_, (x, y, z), _)) in state.vel.iter_mut().zip(&cloud) {
            *vel = Vec4::new(x, y, z, 0.0);
        }
        // Pairs of neighbours, a vertex alone or its own twin now and then.
        let mut rest = vec![RestVertex::default(); n];
        let (mut v, mut bits) = (0, pairing);
        while v < n {
            let kind = bits % 4;
            bits = bits.rotate_right(2) ^ 0x9E37_79B9;
            let twin = |v: usize| u32::try_from(v).expect("few vertices") + 1;
            match kind {
                0 => v += 1,
                1 => {
                    rest[v].twin = twin(v);
                    v += 1;
                }
                _ if v + 1 < n => {
                    (rest[v].twin, rest[v + 1].twin) = (twin(v + 1), twin(v));
                    v += 2;
                }
                _ => v += 1,
            }
        }
        let start = state.clone();
        mirror(&mut state, &rest);

        for (i, vertex) in rest.iter().enumerate() {
            let Some(j) = (vertex.twin as usize).checked_sub(1) else {
                prop_assert_eq!((state.pos[i], state.vel[i]), (start.pos[i], start.vel[i]));
                continue;
            };
            prop_assert_eq!(state.pos[i].w, start.pos[i].w);
            if start.pos[i].w == 0.0 || start.pos[j].w == 0.0 {
                prop_assert_eq!((state.pos[i], state.vel[i]), (start.pos[i], start.vel[i]));
                continue;
            }
            prop_assert_eq!(state.pos[i].truncate(), state.pos[j].truncate() * FLIP);
            prop_assert_eq!(state.vel[i].truncate(), state.vel[j].truncate() * FLIP);
            if i == j {
                prop_assert_eq!((state.pos[i].x, state.vel[i].x), (0.0, 0.0));
            }
            // Up and back the pair is where it was, and as fast; no faster in all.
            let mean = |s: &State| (s.pos[i] + s.pos[j]) * 0.5;
            prop_assert!((mean(&state) - mean(&start)).yz().abs().max_element() <= 1e-3);
            let fast = |s: &State| s.vel[i].length_squared() + s.vel[j].length_squared();
            prop_assert!(fast(&state) <= fast(&start) * (1.0 + 1e-5));
        }
        let once = state.clone();
        mirror(&mut state, &rest);
        prop_assert_eq!((&state.pos, &state.vel), (&once.pos, &once.vel));
    }
}

/// A garment on one side of the body only, and none at all.
#[test]
fn a_garment_on_one_side_has_no_twins() {
    let cells: BTreeSet<Cell> = [(1, 0, 0), (2, 0, 0), (1, 1, 0)].into();
    let mut made = Made::of(&cells, &cells, 0, 0, &[(0, 1, 2)]);
    assert!(made.twins(&mut TwinWork::default()));
    // The second copy goes: the first has nothing to face.
    let kept = made.vertex_base[2] as usize;
    made.positions.truncate(kept);
    made.rest.truncate(kept);
    made.vertex_base.truncate(3);
    made.indices.retain(|&v| (v as usize) < kept);
    assert!(!made.twins(&mut TwinWork::default()));
    assert!(made.alone());

    let mut none = Made::of(&cells, &cells, 0, 0, &[]);
    none.positions.clear();
    none.rest.clear();
    none.vertex_base = vec![0];
    assert!(!none.twins(&mut TwinWork::default()));
}
