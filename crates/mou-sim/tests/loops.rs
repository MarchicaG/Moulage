//! The loops of free border of a sewn garment, their classes and their weight (M4-T06b,
//! D83), on garments made by hand: through seams, over the mouths of darts, across the fold
//! and through the mirrored copies; the chains that do not close; the classes read from a
//! pose; the tapes in the packed garment and the weight in `pos.w`.
//!
//! The invariants are those of `loops_common::check_loops`; here each case adds what is
//! known of it. The garments of `tests/golden/` are in `crates/mou-core/tests/sim_loops_golden.rs`.

// Floats are compared to the bit here: the same bytes is the point.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

#[allow(dead_code)]
mod loops_common;
#[allow(dead_code)]
mod mesh_common;

use glam::Vec4;
use loops_common::{
    BOTTOM, Dressed, LEFT, Looped, Made, RIGHT, STEP_MM, TOP, check_loops, dart, dress, hung,
    inputs, join, loop_at, p, packed, panel, rect, twin, worn_meshes,
};
use mesh_common::outline;
use mou_pattern::outline::CentreKind;
use mou_pattern::seams::{Seam, SeamKind};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{
    BAND_CLOTH_MM, BAND_JUMP, Band, Fabric, NoCollider, Settings, band_areas, inv_area_with, step,
};
use mou_sim::pack::{
    Garment, Metric, PackError, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_taped,
};
use mou_sim::sew::{HIGH_COSINE, LoopClass, Loops, Sewing, loops, sew};
use proptest::prelude::*;

fn checked(made: &[Made], seams: &[Seam], what: &str) -> (Dressed, Looped) {
    let dressed = dress(made, seams, STEP_MM);
    let looped = check_loops(
        &inputs(made),
        &dressed.meshes,
        seams,
        &dressed.sewing,
        &dressed.loops,
        what,
    );
    (dressed, looped)
}

/// The loop through the point `(x, y)` of the table.
fn through(dressed: &Dressed, made: &[Made], x: f64, y: f64) -> usize {
    loop_at(dressed, made, p(x, y)).unwrap_or_else(|| panic!("no loop through ({x}, {y})"))
}

/// The classes read with the garment hung flat from its top.
fn classified(dressed: &mut Dressed, made: &[Made]) -> Vec<[f32; 3]> {
    let pose = hung(&worn_meshes(made, &dressed.meshes));
    dressed.loops.classify(&pose);
    pose
}

// ---------------------------------------------------------------------------
// Loops
// ---------------------------------------------------------------------------

#[test]
fn a_piece_on_its_own_is_one_loop_round_it() {
    let made = [Made::new(rect(0.0, 0.0, 300.0, 200.0))];
    let (mut dressed, looped) = checked(&made, &[], "one piece");
    assert_eq!((looped.free, looped.closed, looped.jumps), (100, 100, 0));
    let found = &dressed.loops;
    assert_eq!(found.bands.len(), 1);
    assert_eq!((found.open_chains, found.open_edges), (0, 0));
    assert_eq!(
        found.bands[0],
        Band {
            first: 0,
            count: 100,
            rest0: 1000.0,
            rest1: 1000.0
        }
    );
    // Hung from its top: the cloth is under the top, over the bottom, beside the sides.
    classified(&mut dressed, &made);
    assert!(
        dressed.loops.cosine[0].abs() < 1e-9,
        "{}",
        dressed.loops.cosine[0]
    );
    assert_eq!(dressed.loops.class, [LoopClass::Bare]);
}

#[test]
fn a_tube_has_a_loop_at_each_end_through_its_seam() {
    // A skirt in one piece: the top and the bottom each go round through the seam.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let (mut dressed, looped) = checked(&made, &seams, "tube");
    assert_eq!((looped.free, looped.closed, looped.jumps), (120, 120, 2));
    assert_eq!(dressed.loops.bands.len(), 2);
    let (top, bottom) = (
        through(&dressed, &made, 300.0, 0.0),
        through(&dressed, &made, 300.0, 400.0),
    );
    assert_ne!(top, bottom);
    for k in [top, bottom] {
        let band = dressed.loops.bands[k];
        // Sixty segments and the vertex the seam is crossed from.
        assert_eq!((band.count, band.rest0, band.rest1), (61, 600.0, 600.0));
        assert_eq!(dressed.loops.jumps(k), 1);
    }
    // The jump is between the two ends of the top, which the seam sews.
    let ring = dressed.loops.ring(top);
    let at = ring
        .iter()
        .position(|v| v & BAND_JUMP != 0)
        .expect("a jump");
    let (from, to) = (ring[at] & !BAND_JUMP, ring[(at + 1) % ring.len()]);
    assert!(
        dressed
            .sewing
            .pair_links()
            .iter()
            .any(|l| (l.a, l.b) == (from.min(to), from.max(to))),
        "{from} and {to} are a pair"
    );

    classified(&mut dressed, &made);
    assert!((dressed.loops.cosine[top] - 1.0).abs() < 1e-9);
    assert!((dressed.loops.cosine[bottom] + 1.0).abs() < 1e-9);
    assert_eq!(dressed.loops.class[top], LoopClass::High);
    assert_eq!(dressed.loops.class[bottom], LoopClass::Bare);
    assert_eq!(dressed.loops.taped(), 1);
}

#[test]
fn a_waist_goes_through_the_copies_and_the_centres() {
    // Half a skirt in two panels, cut twice: the centre front sewn, the centre back left
    // open (closed in the simulation). The waist crosses four seams.
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Seam)
            .copied(),
        Made::new(rect(300.0, 0.0, 300.0, 400.0))
            .centre(RIGHT, CentreKind::Open)
            .copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT)), twin(0, LEFT)];
    let (dressed, looped) = checked(&made, &seams, "four panels");
    assert_eq!((looped.free, looped.closed, looped.jumps), (240, 240, 8));
    assert_eq!(dressed.loops.bands.len(), 2);
    assert_eq!(dressed.loops.open_chains, 0);
    for k in 0..2 {
        let band = dressed.loops.bands[k];
        assert_eq!((band.count, band.rest0), (124, 1200.0));
        assert_eq!(dressed.loops.jumps(k), 4);
        // Vertices of the two panels and of the two copies.
        let first = [
            dressed.sewing.piece_first[0],
            dressed.sewing.copy_first[0],
            dressed.sewing.piece_first[1],
            dressed.sewing.copy_first[1],
            dressed.sewing.vertices,
        ];
        let mut sorted = first;
        sorted.sort_unstable();
        for w in sorted.windows(2) {
            assert!(
                dressed
                    .loops
                    .ring(k)
                    .iter()
                    .any(|v| (w[0]..w[1]).contains(&(v & !BAND_JUMP))),
                "loop {k} misses the vertices {w:?}"
            );
        }
    }
}

#[test]
fn a_loop_passes_the_fold_without_a_jump() {
    // A front and a back, both on the fold, sewn along the two sides.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 300.0)).centre(LEFT, CentreKind::Fold),
        Made::new(rect(200.0, 0.0, 200.0, 300.0)).centre(RIGHT, CentreKind::Fold),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (dressed, looped) = checked(&made, &seams, "two folds");
    assert_eq!((looped.free, looped.closed, looped.jumps), (160, 160, 4));
    assert_eq!(dressed.loops.bands.len(), 2);
    for k in 0..2 {
        let band = dressed.loops.bands[k];
        assert_eq!((band.count, band.rest0), (82, 800.0));
        assert_eq!(dressed.loops.jumps(k), 2);
    }
    // The vertex of the front on the fold, at the top: its own image, inside the loop.
    let front = &dressed.meshes[0];
    let on_fold = front.edge(TOP as usize)[20];
    assert_eq!(front.mirror[on_fold as usize], on_fold);
    let top = through(&dressed, &made, 100.0, 0.0);
    assert!(dressed.loops.ring(top).contains(&on_fold), "no jump there");
}

#[test]
fn the_mouth_of_a_dart_is_a_jump() {
    // A skirt in one piece with a dart at the waist: the waist crosses its seam and the
    // mouth of the dart, whose two lips end on the border.
    let made = [Made::new(panel(0.0, 300.0, 200.0, 200.0, true))];
    let seams = [join((0, RIGHT), (0, LEFT)), dart(0)];
    let (dressed, _) = checked(&made, &seams, "dart");
    let (top, bottom) = (
        through(&dressed, &made, 0.0, 0.0),
        through(&dressed, &made, 0.0, 200.0),
    );
    assert_eq!(dressed.loops.bands.len(), 2);
    assert_eq!(
        (dressed.loops.jumps(top), dressed.loops.jumps(bottom)),
        (2, 1)
    );
    assert_eq!(dressed.loops.bands[top].rest0, 300.0);
    // The two vertices of the mouth are two at one point of the table.
    let mesh = &dressed.meshes[0];
    let ring = dressed.loops.ring(top);
    let mouth = ring
        .iter()
        .enumerate()
        .filter(|(_, v)| **v & BAND_JUMP != 0)
        .map(|(i, v)| (v & !BAND_JUMP, ring[(i + 1) % ring.len()]))
        .find(|(a, _)| mesh.rest[*a as usize] == p(150.0, 0.0))
        .expect("a jump at the mouth");
    assert_eq!(mesh.rest[mouth.1 as usize], p(150.0, 0.0));
    assert_ne!(mouth.0, mouth.1);
}

#[test]
fn the_legs_of_a_v_are_a_jump_as_wide_as_the_wedge() {
    // A dart drawn as a V, 40 mm wide at the waist: the waist is as long as what is left.
    let wedged = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        vec![p(160.0, 0.0)],
        vec![p(150.0, 90.0)],
        vec![p(120.0, 0.0)],
    ]);
    let made = [Made::new(wedged)];
    let seams = [
        join((0, RIGHT), (0, LEFT)),
        loops_common::seam(SeamKind::Dart, (0, 4), (0, 5), true, false),
    ];
    let (dressed, _) = checked(&made, &seams, "v");
    let top = through(&dressed, &made, 0.0, 0.0);
    assert_eq!(dressed.loops.jumps(top), 2);
    assert_eq!(dressed.loops.bands[top].rest0, 260.0);
    let mesh = &dressed.meshes[0];
    let ring = dressed.loops.ring(top);
    let widest = ring
        .iter()
        .enumerate()
        .filter(|(_, v)| **v & BAND_JUMP != 0)
        .map(|(i, v)| {
            mesh.rest[(v & !BAND_JUMP) as usize]
                .distance(mesh.rest[ring[(i + 1) % ring.len()] as usize])
        })
        .fold(0.0, f64::max);
    // The side seam is 300 mm wide on the table, the wedge 40.
    assert_eq!(widest, 300.0);
}

#[test]
fn a_corner_of_three_pieces_is_crossed_in_one_jump() {
    // Three pieces round a point of the border: the first is sewn to the second along its
    // right side and to the third along its bottom. At the inner corner the border leaves
    // the second and goes on along the third, which no pair sews to each other.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 200.0)),
        Made::new(rect(200.0, 0.0, 200.0, 200.0)),
        Made::new(rect(0.0, 200.0, 200.0, 200.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT)), join((0, BOTTOM), (2, TOP))];
    let (dressed, looped) = checked(&made, &seams, "corner");
    assert_eq!((looped.free, looped.closed, looped.jumps), (160, 160, 3));
    assert_eq!(dressed.loops.bands.len(), 1);
    assert_eq!(dressed.loops.bands[0].rest0, 1600.0);
    let ring = dressed.loops.ring(0);
    let direct = |a: u32, b: u32| {
        dressed
            .sewing
            .pair_links()
            .iter()
            .any(|l| (l.a, l.b) == (a.min(b), a.max(b)))
    };
    let across: Vec<bool> = ring
        .iter()
        .enumerate()
        .filter(|(_, v)| **v & BAND_JUMP != 0)
        .map(|(i, v)| direct(v & !BAND_JUMP, ring[(i + 1) % ring.len()]))
        .collect();
    assert_eq!(
        across.iter().filter(|d| !**d).count(),
        1,
        "one jump over the vertex of the first piece: {across:?}"
    );
}

#[test]
fn mirrored_sleeves_have_a_loop_each() {
    let made = [Made::new(rect(100.0, 0.0, 320.0, 200.0))
        .gathered(BOTTOM, 1.6)
        .copied()];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let (mut dressed, looped) = checked(&made, &seams, "sleeves");
    assert_eq!((looped.closed, looped.jumps), (128, 4));
    assert_eq!(dressed.loops.bands.len(), 4);
    let n = dressed.sewing.copy_first[0];
    for k in 0..4 {
        let ring = dressed.loops.ring(k);
        let copy = ring[0] & !BAND_JUMP >= n;
        assert!(
            ring.iter().all(|v| (v & !BAND_JUMP >= n) == copy),
            "loop {k} on the sleeve and on its copy"
        );
    }
    // The bottoms are gathered: tapes as long as the cord. The tops are bare until a pose
    // says they are high.
    let cords: Vec<usize> = (0..4)
        .filter(|&k| dressed.loops.class[k] == LoopClass::Cord)
        .collect();
    assert_eq!(cords.len(), 2);
    for &k in &cords {
        let band = dressed.loops.bands[k];
        assert_eq!((band.rest0, band.rest1), (320.0, 200.0));
    }
    assert_eq!(dressed.loops.taped(), 2);
    // The cord of the sewing is as long as the tape.
    let cord: f64 = dressed
        .sewing
        .cord_links()
        .iter()
        .map(|l| f64::from(l.rest1))
        .sum();
    assert!((cord - 400.0).abs() < 1e-3);

    // Upside down the bottoms have the cloth under them: they are cords all the same.
    let worn = worn_meshes(&made, &dressed.meshes);
    let upside_down: Vec<[f32; 3]> = hung(&worn).iter().map(|q| [q[0], -q[1], q[2]]).collect();
    dressed.loops.classify(&upside_down);
    for &k in &cords {
        assert!((dressed.loops.cosine[k] - 1.0).abs() < 1e-9);
        assert_eq!(dressed.loops.class[k], LoopClass::Cord);
    }
    assert_eq!(dressed.loops.taped(), 2);
    // The right way up the tops are high, and classifying again takes back nothing wrong.
    classified(&mut dressed, &made);
    assert_eq!(dressed.loops.taped(), 4);
    assert_eq!(
        dressed
            .loops
            .class
            .iter()
            .filter(|c| **c == LoopClass::High)
            .count(),
        2
    );
}

#[test]
fn a_loop_gathered_in_part_is_a_cord_as_long_as_what_is_left() {
    let made = [Made::new(rect(0.0, 0.0, 320.0, 200.0)).gathered(BOTTOM, 1.6)];
    let (dressed, _) = checked(&made, &[], "part");
    assert_eq!(dressed.loops.class, [LoopClass::Cord]);
    let band = dressed.loops.bands[0];
    assert_eq!((band.rest0, band.rest1), (1040.0, 920.0));
}

// ---------------------------------------------------------------------------
// Chains that do not close
// ---------------------------------------------------------------------------

#[test]
fn half_a_garment_has_chains_and_they_are_counted() {
    // The mirror off: the centre is there, the copy is not.
    for kind in [CentreKind::Seam, CentreKind::Open] {
        let made = [Made::new(rect(0.0, 0.0, 250.0, 400.0)).centre(LEFT, kind)];
        let seams: Vec<Seam> = if kind == CentreKind::Seam {
            vec![twin(0, LEFT)]
        } else {
            Vec::new()
        };
        let (dressed, looped) = checked(&made, &seams, "half");
        assert_eq!(dressed.sewing.unpaired, 1);
        assert_eq!(dressed.loops.bands.len(), 0);
        assert_eq!(
            (dressed.loops.open_chains, dressed.loops.open_edges),
            (1, 90)
        );
        assert_eq!((looped.free, looped.closed), (90, 0));
        assert_eq!(dressed.loops.taped(), 0);
    }

    // Two panels, both centres without their other side: the top and the bottom are two
    // chains, each through the side seam.
    let made = [
        Made::new(rect(0.0, 0.0, 250.0, 400.0)).centre(LEFT, CentreKind::Seam),
        Made::new(rect(250.0, 0.0, 250.0, 400.0)).centre(RIGHT, CentreKind::Open),
    ];
    let seams = [twin(0, LEFT), join((0, RIGHT), (1, LEFT))];
    let (dressed, _) = checked(&made, &seams, "half, two panels");
    assert_eq!(dressed.loops.bands.len(), 0);
    assert_eq!(
        (dressed.loops.open_chains, dressed.loops.open_edges),
        (2, 100)
    );
}

#[test]
fn three_borders_at_one_point_are_chains() {
    // One side sewn twice (a pocket bag): three pieces leave the seam, and at its two ends
    // three free borders meet. No loop can be told there.
    let made = [
        Made::new(rect(0.0, 0.0, 200.0, 200.0)),
        Made::new(rect(200.0, 0.0, 200.0, 200.0)),
        Made::new(rect(200.0, 300.0, 200.0, 200.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT)), join((0, RIGHT), (2, LEFT))];
    let (dressed, looped) = checked(&made, &seams, "three borders");
    assert_eq!(dressed.loops.bands.len(), 0);
    assert_eq!(
        (dressed.loops.open_chains, dressed.loops.open_edges),
        (3, 180)
    );
    assert_eq!(looped.free, 180);
}

#[test]
fn what_is_not_a_garment_gives_no_loop_and_no_panic() {
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 200.0)),
        Made::new(rect(300.0, 0.0, 300.0, 200.0)),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let dressed = dress(&made, &seams, STEP_MM);
    let pieces = inputs(&made);
    let mut found = Loops::new();
    // Nothing sewn yet: no vertex, no loop.
    loops(&pieces, &dressed.meshes, &Sewing::new(), &mut found);
    assert_eq!((found.bands.len(), found.open_chains), (0, 0));
    // A piece without its mesh, pieces without meshes, meshes without pieces.
    let mut sewing = Sewing::new();
    sew(&pieces, &dressed.meshes[..1], &seams, &mut sewing);
    loops(&pieces, &dressed.meshes[..1], &sewing, &mut found);
    // The piece that is there has a side in a seam that cannot be sewn: its border is a
    // chain from one end of that side to the other.
    assert_eq!(found.bands.len(), 0);
    assert_eq!((found.open_chains, found.open_edges), (1, 80));
    loops(&pieces[..1], &dressed.meshes, &dressed.sewing, &mut found);
    loops(&pieces, &dressed.meshes[..0], &dressed.sewing, &mut found);
    assert_eq!(found.bands.len(), 0);
    // The sewing of another garment: fewer vertices than the meshes have.
    let other = dress(&made[..1], &[], STEP_MM);
    loops(&pieces, &dressed.meshes, &other.sewing, &mut found);
    // A pose that is not of the garment.
    found.classify(&[]);
    found.classify(&[[f32::NAN; 3]; 7]);
    let mut empty = Loops::new();
    empty.classify(&[[0.0; 3]]);
    assert_eq!(empty.ring(3), &[] as &[u32]);
}

#[test]
fn the_same_loops_whatever_the_buffers_held() {
    let big = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Seam)
            .gathered(BOTTOM, 1.5)
            .copied(),
        Made::new(rect(300.0, 0.0, 300.0, 400.0)).copied(),
    ];
    let big_seams = [join((0, RIGHT), (1, LEFT)), twin(0, LEFT)];
    let small = [Made::new(panel(0.0, 300.0, 200.0, 180.0, true))];
    let small_seams = [join((0, RIGHT), (0, LEFT)), dart(0)];
    let mut a = dress(&big, &big_seams, STEP_MM);
    let mut b = dress(&small, &small_seams, STEP_MM);
    let (pose_a, pose_b) = (classified(&mut a, &big), classified(&mut b, &small));
    // The first is open at the back: one loop round the four panels, a cord for its hems.
    assert_eq!((a.loops.bands.len(), b.loops.bands.len()), (1, 2));
    assert_eq!(a.loops.class, [LoopClass::Cord]);

    let mut found = b.loops.clone();
    loops(&inputs(&big), &a.meshes, &a.sewing, &mut found);
    found.classify(&pose_a);
    assert_eq!(found, a.loops);
    loops(&inputs(&small), &b.meshes, &b.sewing, &mut found);
    found.classify(&pose_b);
    assert_eq!(found, b.loops);
}

// ---------------------------------------------------------------------------
// Classes
// ---------------------------------------------------------------------------

#[test]
fn the_class_is_the_mean_cosine_against_the_threshold() {
    // A tube whose top is tilted: every vertex at `(x, y)` of the table is at
    // `(x, −y·cos t, y·sin t)`: the cloth leaves the top at the angle `t` from the vertical.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let top = through(&dressed, &made, 300.0, 0.0);
    let rest = &dressed.meshes[0].rest;
    for (degrees, class) in [
        (0.0_f64, LoopClass::High),
        (50.0, LoopClass::High),
        (59.9, LoopClass::High),
        (60.1, LoopClass::Bare),
        (90.0, LoopClass::Bare),
        (180.0, LoopClass::Bare),
    ] {
        let t = degrees.to_radians();
        let pose: Vec<[f32; 3]> = rest
            .iter()
            .map(|q| [q.x as f32, (-q.y * t.cos()) as f32, (q.y * t.sin()) as f32])
            .collect();
        dressed.loops.classify(&pose);
        let cosine = dressed.loops.cosine[top];
        assert!((cosine - t.cos()).abs() < 1e-6, "{degrees}°: {cosine}");
        assert_eq!(dressed.loops.class[top], class, "{degrees}°");
        assert_eq!(cosine >= HIGH_COSINE, class == LoopClass::High);
    }
}

#[test]
fn the_cosine_is_weighted_by_the_paper_and_skips_what_has_no_direction() {
    // A square on its own, hung by a corner so that two sides have the cloth under them at
    // 45° and two over them: the mean is 0. Then with one side squashed to a point in the
    // pose: it has no direction, and the mean is that of the three others.
    let made = [Made::new(rect(0.0, 0.0, 200.0, 200.0))];
    let mut dressed = dress(&made, &[], STEP_MM);
    let rest = &dressed.meshes[0].rest;
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let pose: Vec<[f32; 3]> = rest
        .iter()
        .map(|q| [((q.x - q.y) * s) as f32, (-(q.x + q.y) * s) as f32, 0.0])
        .collect();
    dressed.loops.classify(&pose);
    assert!(dressed.loops.cosine[0].abs() < 1e-6);

    // The top (y = 0 on the table) squashed onto its first vertex.
    let squashed: Vec<[f32; 3]> = rest
        .iter()
        .zip(&pose)
        .map(|(q, at)| if q.y == 0.0 { pose[0] } else { *at })
        .collect();
    assert_eq!(rest[0], p(0.0, 0.0));
    dressed.loops.classify(&squashed);
    let cosine = dressed.loops.cosine[0];
    assert!(cosine.is_finite());
    // The left side has the cloth under it (+cos 45°), the bottom and the right over them;
    // the segments next to the squashed corners turn a little, hence the tolerance.
    assert!((cosine + s / 3.0).abs() < 0.02, "{cosine}");
}

// ---------------------------------------------------------------------------
// The packed garment
// ---------------------------------------------------------------------------

#[test]
fn the_tapes_are_packed_and_the_high_ones_weigh() {
    // A skirt with a gathered hem: the waist is high, the hem a cord.
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Fold)
            .gathered(BOTTOM, 1.5),
        Made::new(rect(300.0, 0.0, 300.0, 400.0))
            .centre(RIGHT, CentreKind::Open)
            .gathered(BOTTOM, 1.5)
            .copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (mut dressed, _) = checked(&made, &seams, "skirt");
    let pose = classified(&mut dressed, &made);
    let worn = worn_meshes(&made, &dressed.meshes);
    let found = &dressed.loops;
    let (waist, hem) = (
        through(&dressed, &made, 150.0, 0.0),
        through(&dressed, &made, 150.0, 400.0),
    );
    assert_eq!(found.class[waist], LoopClass::High);
    assert_eq!(found.class[hem], LoopClass::Cord);

    let plain = packed(&worn, &pose, &dressed.sewing, None);
    let taped = packed(&worn, &pose, &dressed.sewing, Some(found));
    assert!(plain.bands.is_empty() && plain.band_vertices.is_empty());

    // The tapes: the loops that have one, in their order, one after the other.
    assert_eq!(taped.bands.len(), 2);
    let mut at = 0;
    for (band, k) in taped.bands.iter().zip([waist.min(hem), waist.max(hem)]) {
        let ring = found.ring(k);
        assert_eq!((band.first, band.count as usize), (at, ring.len()));
        assert_eq!(&taped.band_vertices[at as usize..][..ring.len()], ring);
        assert_eq!(
            (band.rest0, band.rest1),
            (found.bands[k].rest0, found.bands[k].rest1)
        );
        at += band.count;
    }
    assert_eq!(taped.band_vertices.len(), at as usize);
    let of = |k: usize| taped.bands[usize::from(k != waist.min(hem))];
    assert_eq!((of(waist).rest0, of(waist).rest1), (1200.0, 1200.0));
    assert_eq!((of(hem).rest0, of(hem).rest1), (1200.0, 800.0));

    // The weight: what the probes of M4-T07c and T13a did to the state by hand
    // (`weigh` in `mou-core/tests/common/sim_probe.rs`), with the same two functions.
    let mut state = plain.state();
    let ring = found.ring(waist);
    band_areas(ring, found.bands[waist].rest0, BAND_CLOTH_MM, |v, mm2| {
        state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
    });
    let packed_state = taped.state();
    assert_eq!(
        bytemuck::cast_slice::<Vec4, u8>(&packed_state.pos),
        bytemuck::cast_slice::<Vec4, u8>(&state.pos),
        "pos.w to the bit"
    );
    // 133 mm of cloth for every mm of waist, and nothing on the hem or anywhere else.
    let added: f64 = plain
        .positions
        .iter()
        .zip(&taped.positions)
        .map(|(a, b)| 1.0 / f64::from(b[3]) - 1.0 / f64::from(a[3]))
        .sum();
    assert!((added / (133.0 * 1200.0) - 1.0).abs() < 1e-5, "{added}");
    let on_waist: Vec<usize> = ring.iter().map(|v| (v & !BAND_JUMP) as usize).collect();
    for (v, (a, b)) in plain.positions.iter().zip(&taped.positions).enumerate() {
        assert_eq!(a[..3], b[..3], "vertex {v} moved");
        assert_eq!(a[3] != b[3], on_waist.contains(&v), "vertex {v}");
        assert!(b[3] <= a[3] && b[3] > 0.0);
    }
    // Every other buffer is the same.
    let (a, b) = (plain.bytes().all(), taped.bytes().all());
    for (k, (a, b)) in a.iter().zip(&b).enumerate() {
        assert_eq!(a == b, !matches!(k, 0 | 12 | 13), "buffer {k}");
    }

    // The reference solver takes a step on it.
    let mut state = taped.state();
    step(
        &mut state,
        &taped.cloth(),
        &Fabric::TELA,
        &Settings::default(),
        &NoCollider,
    );
    assert!(state.is_finite());
}

#[test]
fn a_gathered_waist_weighs_and_a_gathered_hem_does_not() {
    // D90: the weight follows the cosine, not the class. Both rims gathered ×1.5: two cords,
    // the waist with the cloth under it (cosine 1), the hem with the cloth over it (−1).
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Fold)
            .gathered(TOP, 1.5)
            .gathered(BOTTOM, 1.5),
        Made::new(rect(300.0, 0.0, 300.0, 400.0))
            .centre(RIGHT, CentreKind::Open)
            .gathered(TOP, 1.5)
            .gathered(BOTTOM, 1.5)
            .copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let (mut dressed, _) = checked(&made, &seams, "gathered skirt");
    let pose = classified(&mut dressed, &made);
    let worn = worn_meshes(&made, &dressed.meshes);
    let found = &dressed.loops;
    let (waist, hem) = (
        through(&dressed, &made, 150.0, 0.0),
        through(&dressed, &made, 150.0, 400.0),
    );
    assert_eq!(found.class[waist], LoopClass::Cord);
    assert_eq!(found.class[hem], LoopClass::Cord);
    assert!(
        found.cosine[waist] >= HIGH_COSINE,
        "{}",
        found.cosine[waist]
    );
    assert!(found.cosine[hem] < HIGH_COSINE, "{}", found.cosine[hem]);

    let plain = packed(&worn, &pose, &dressed.sewing, None);
    let taped = packed(&worn, &pose, &dressed.sewing, Some(found));
    // The tapes stay the cord's. The hem, posed as wide as its paper, starts from there
    // (D93) and ends at the paper over the ratio; the waist, which the garment hangs from,
    // is as long as its cord from the first step (D192).
    assert_eq!(taped.bands.len(), 2);
    let of = |k: usize| taped.bands[usize::from(k != waist.min(hem))];
    assert_eq!((of(waist).rest0, of(waist).rest1), (800.0, 800.0));
    assert_eq!((of(hem).rest0, of(hem).rest1), (1200.0, 800.0));

    // The weight of the waist as long as its paper, with the functions of the high loops;
    // nothing on the hem.
    let mut state = plain.state();
    band_areas(
        found.ring(waist),
        found.bands[waist].rest0,
        BAND_CLOTH_MM,
        |v, mm2| {
            state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
        },
    );
    assert_eq!(
        bytemuck::cast_slice::<Vec4, u8>(&taped.state().pos),
        bytemuck::cast_slice::<Vec4, u8>(&state.pos),
        "pos.w to the bit"
    );
    let on_waist: Vec<usize> = found
        .ring(waist)
        .iter()
        .map(|v| (v & !BAND_JUMP) as usize)
        .collect();
    for (v, (a, b)) in plain.positions.iter().zip(&taped.positions).enumerate() {
        assert_eq!(a[3] != b[3], on_waist.contains(&v), "vertex {v}");
    }

    // Upside down the two swap: the hem weighs and the waist does not.
    let upside_down: Vec<[f32; 3]> = pose.iter().map(|q| [q[0], -q[1], q[2]]).collect();
    dressed.loops.classify(&upside_down);
    let found = &dressed.loops;
    assert_eq!(
        (found.class[waist], found.class[hem]),
        (LoopClass::Cord, LoopClass::Cord)
    );
    let flipped = packed(&worn, &upside_down, &dressed.sewing, Some(found));
    let plain = packed(&worn, &upside_down, &dressed.sewing, None);
    let on_hem: Vec<usize> = found
        .ring(hem)
        .iter()
        .map(|v| (v & !BAND_JUMP) as usize)
        .collect();
    for (v, (a, b)) in plain.positions.iter().zip(&flipped.positions).enumerate() {
        assert_eq!(a[3] != b[3], on_hem.contains(&v), "vertex {v}");
    }
}

#[test]
fn a_cord_on_the_threshold_weighs_and_just_under_it_does_not() {
    // A tube gathered at the top, its cosine written by hand around the threshold.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0)).gathered(TOP, 1.5)];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let worn = worn_meshes(&made, &dressed.meshes);
    let pose = hung(&worn);
    let top = through(&dressed, &made, 300.0, 0.0);
    assert_eq!(dressed.loops.class[top], LoopClass::Cord);
    let plain = packed(&worn, &pose, &dressed.sewing, None);
    // The cosine is set by hand around the threshold: the rule reads it, and nothing else.
    for (cosine, weighs) in [
        (HIGH_COSINE, true),
        (HIGH_COSINE - 1e-9, false),
        (1.0, true),
        (-0.76, false),
    ] {
        dressed.loops.cosine[top] = cosine;
        let taped = packed(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
        assert_eq!(taped.bands.len(), 1);
        let changed = plain
            .positions
            .iter()
            .zip(&taped.positions)
            .any(|(a, b)| a[3] != b[3]);
        assert_eq!(changed, weighs, "cosine {cosine}");
    }
}

#[test]
fn the_tape_of_a_cord_starts_as_long_as_its_loop_is_posed() {
    // D93. A tube whose top was opened by 1.5 and is gathered back, posed as it was on the
    // body before it was opened: two thirds as wide as the table. The cloth is over the
    // cord, as at the bottom of a sleeve: the cosine is written by hand, as in
    // `a_cord_on_the_threshold_weighs_and_just_under_it_does_not`.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0)).gathered(TOP, 1.5)];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let worn = worn_meshes(&made, &dressed.meshes);
    let pose: Vec<[f32; 3]> = hung(&worn)
        .iter()
        .map(|q| [q[0] * (2.0 / 3.0), q[1], q[2]])
        .collect();
    dressed.loops.classify(&pose);
    let top = through(&dressed, &made, 300.0, 0.0);
    assert_eq!(dressed.loops.class[top], LoopClass::Cord);
    assert!(dressed.loops.cosine[top] >= HIGH_COSINE);
    dressed.loops.cosine[top] = SLEEVE_COSINE;
    let found = &dressed.loops;
    // The loop itself still says its paper.
    assert_eq!(
        (found.bands[top].rest0, found.bands[top].rest1),
        (600.0, 400.0)
    );

    // The pieces of cord start from the pose too.
    let mut sewing = dressed.sewing.clone();
    let start: Vec<Vec4> = pose
        .iter()
        .map(|q| Vec4::new(q[0], q[1], q[2], 0.0))
        .collect();
    sewing.set_start(&start);
    for (link, paper) in sewing.cord_links().iter().zip(dressed.sewing.cord_links()) {
        assert!((link.rest0 - paper.rest0 * (2.0 / 3.0)).abs() < 1e-4);
        assert!(
            (link.rest0 - link.rest1).abs() < 1e-4,
            "posed as long as its cord"
        );
        assert_eq!(link.rest1, paper.rest1);
    }

    let taped = packed(&worn, &pose, &sewing, Some(found));
    assert_eq!(taped.bands.len(), 1);
    let band = taped.bands[0];
    // As long as the loop is where it starts, summed as the solver sums it: the tape is
    // neither slack nor short when the ramp is 0.
    let ring = &taped.band_vertices[band.first as usize..(band.first + band.count) as usize];
    let at = |k: usize| {
        let [x, y, z, _] = taped.positions[(ring[k % ring.len()] & !BAND_JUMP) as usize];
        glam::Vec3::new(x, y, z)
    };
    let posed: f32 = (0..ring.len())
        .filter(|&k| ring[k] & BAND_JUMP == 0)
        .map(|k| at(k).distance(at(k + 1)))
        .sum();
    assert_eq!(band.rest0, posed);
    assert!((band.rest0 - 400.0).abs() < 1e-2, "{}", band.rest0);
    assert_eq!(band.rest1, found.bands[top].rest1);

    // With the cloth over it, it has no weight.
    let plain = packed(&worn, &pose, &sewing, None);
    assert_eq!(
        bytemuck::cast_slice::<Vec4, u8>(&taped.state().pos),
        bytemuck::cast_slice::<Vec4, u8>(&plain.state().pos),
        "pos.w to the bit"
    );

    // A high loop keeps its paper whatever the pose: the same tube, not gathered.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let worn = worn_meshes(&made, &dressed.meshes);
    dressed.loops.classify(&pose);
    let top = through(&dressed, &made, 300.0, 0.0);
    assert_eq!(dressed.loops.class[top], LoopClass::High);
    let taped = packed(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
    assert_eq!((taped.bands[0].rest0, taped.bands[0].rest1), (600.0, 600.0));
}

/// The cosine of a gathered loop with the cloth over it: the bottom of a puffed sleeve of
/// the reference garments (D90).
const SLEEVE_COSINE: f64 = -0.76;

/// How much wider than its cord a gathered waist is posed, mm of its loop: on the working
/// surface of the body, as the high loops are.
const POSED_WIDER_MM: f32 = 10.0;

#[test]
fn the_tape_of_a_cord_the_garment_hangs_from_is_as_long_as_its_cord_at_once() {
    // D192. The tube of D93, gathered at the top and posed a little wider than its cord,
    // as a waist is on the working surface. With the cloth under the cord the garment hangs
    // from it: the tape is as long as the cord from the first step, shorter than the loop
    // by what it is posed wider, and so it presses on the skin at once, as the tape of a
    // high loop does. With the cloth over it (the cosine by hand) the same loop starts
    // from the pose (D93).
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0)).gathered(TOP, 1.5)];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let worn = worn_meshes(&made, &dressed.meshes);
    let cord = 400.0_f32;
    let pose: Vec<[f32; 3]> = hung(&worn)
        .iter()
        .map(|q| [q[0] * ((cord + POSED_WIDER_MM) / 600.0), q[1], q[2]])
        .collect();
    dressed.loops.classify(&pose);
    let top = through(&dressed, &made, 300.0, 0.0);
    assert_eq!(dressed.loops.class[top], LoopClass::Cord);
    assert!(dressed.loops.cosine[top] >= HIGH_COSINE);
    assert_eq!(dressed.loops.bands[top].rest1, cord);
    let posed = |garment: &Garment| -> f32 {
        let band = garment.bands[0];
        let ring = &garment.band_vertices[band.first as usize..(band.first + band.count) as usize];
        let at = |k: usize| {
            let [x, y, z, _] = garment.positions[(ring[k % ring.len()] & !BAND_JUMP) as usize];
            glam::Vec3::new(x, y, z)
        };
        (0..ring.len())
            .filter(|&k| ring[k] & BAND_JUMP == 0)
            .map(|k| at(k).distance(at(k + 1)))
            .sum()
    };

    let hanging = packed(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
    let band = hanging.bands[0];
    assert_eq!((band.rest0, band.rest1), (cord, cord));
    let slack = posed(&hanging) - band.rest0;
    assert!((slack - POSED_WIDER_MM).abs() < 1e-2, "{slack}");

    // On the threshold it hangs still; just under it, and at the bottom of a sleeve, not.
    for (cosine, hangs) in [
        (HIGH_COSINE, true),
        (HIGH_COSINE - 1e-9, false),
        (SLEEVE_COSINE, false),
    ] {
        dressed.loops.cosine[top] = cosine;
        let taped = packed(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
        let band = taped.bands[0];
        let start = if hangs { cord } else { posed(&taped) };
        assert_eq!((band.rest0, band.rest1), (start, cord), "cosine {cosine}");
    }
}

#[test]
fn without_a_tape_the_garment_is_the_one_of_before() {
    // A tube lying flat: neither rim is high. And a garment with no loop at all.
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let worn = worn_meshes(&made, &dressed.meshes);
    let flat: Vec<[f32; 3]> = worn[0]
        .rest
        .iter()
        .map(|q| [q.x as f32, 0.0, q.y as f32])
        .collect();
    dressed.loops.classify(&flat);
    assert_eq!(dressed.loops.class, [LoopClass::Bare; 2]);
    let plain = packed(&worn, &flat, &dressed.sewing, None);
    let bare = packed(&worn, &flat, &dressed.sewing, Some(&dressed.loops));
    assert_eq!(bare, plain);
    let none = packed(&worn, &flat, &dressed.sewing, Some(&Loops::new()));
    assert_eq!(none, plain);
}

#[test]
fn loops_that_are_not_of_the_garment_are_refused() {
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut dressed = dress(&made, &seams, STEP_MM);
    let pose = classified(&mut dressed, &made);
    let worn = worn_meshes(&made, &dressed.meshes);
    let pieces: Vec<PackPiece<'_>> = worn
        .iter()
        .map(|mesh| PackPiece { mesh, piece: 0 })
        .collect();
    let input = PackInput {
        pieces: &pieces,
        positions: Positions::Xyz(&pose),
        metric0: Metric::Paper,
        links: &dressed.sewing.links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_NONE,
    };
    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    assert_eq!(
        pack_taped(&input, &dressed.loops, &mut ws, &mut garment),
        Ok(())
    );
    assert_eq!(garment.bands.len(), 1);

    let n = garment.vertex_count() as u32;
    let mut past = dressed.loops.clone();
    let last = past.vertices.len() - 1;
    past.vertices[last] = n | (past.vertices[last] & BAND_JUMP);
    let mut short = dressed.loops.clone();
    short.vertices.truncate(last);
    let mut unclassed = dressed.loops.clone();
    unclassed.class.pop();
    let mut uncosined = dressed.loops.clone();
    uncosined.cosine.pop();
    for (bad, error) in [
        (&past, PackError::Index("loops")),
        (&short, PackError::Length("loops")),
        (&unclassed, PackError::Length("loops")),
        (&uncosined, PackError::Length("loops")),
    ] {
        assert_eq!(pack_taped(&input, bad, &mut ws, &mut garment), Err(error));
        assert_eq!(garment, Garment::new(), "nothing left");
    }
    // And the same buffers pack the good ones again.
    assert_eq!(
        pack_taped(&input, &dressed.loops, &mut ws, &mut garment),
        Ok(())
    );
    let mut fresh = Garment::new();
    pack(&input, &mut PackWorkspace::new(), &mut fresh).expect("a garment");
    assert_eq!(garment.indices, fresh.indices);
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// What closes a centre of the garments of the property.
fn centre_kind(k: u8) -> CentreKind {
    match k {
        0 => CentreKind::Fold,
        1 => CentreKind::Seam,
        _ => CentreKind::Open,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Half a skirt of one to three panels of any shape from the centre front to the centre
    /// back, some with a dart at the waist, some gathered at the hem; each centre on the
    /// fold, sewn or left open; at any step. With its mirror (copies, or halves across the
    /// fold) every free segment is in one of two loops, the waist and the hem, that cross
    /// every seam, every mouth and both centres, as long as the paper (the hem: its tape as
    /// long as its cords); hung, the waist is high and weighs what the probe weighed. With
    /// the mirror off there is no loop: two chains, counted with all their segments.
    #[test]
    fn half_a_skirt_closes_into_a_waist_and_a_hem(
        panels in prop::collection::vec(
            (
                90.0..260.0_f64,
                90.0..400.0_f64,
                90.0..400.0_f64,
                any::<bool>(),
                prop_oneof![Just(1.0_f64), 1.2..2.5_f64],
            ),
            1..4,
        ),
        front in 0..3_u8,
        back in 0..3_u8,
        mirror in any::<bool>(),
        step in 8.0..22.0_f64,
    ) {
        let n = panels.len();
        let last = n - 1;
        // One fold at most on a piece; no fold without the mirror (a piece on the fold is
        // both its halves).
        let front = if mirror { centre_kind(front) } else { centre_kind(front.max(1)) };
        let back = if !mirror || (n == 1 && front == CentreKind::Fold) {
            centre_kind(back.max(1))
        } else {
            centre_kind(back)
        };
        let made: Vec<Made> = panels
            .iter()
            .enumerate()
            .map(|(i, &(w, l, r, darted, ratio))| {
                let mut piece = Made::new(panel(1000.0 * i as f64, w, l, r, darted));
                let mut folded = false;
                if i == 0 {
                    piece = piece.centre(LEFT, front);
                    folded |= front == CentreKind::Fold;
                }
                if i == last {
                    piece = piece.centre(RIGHT, back);
                    folded |= back == CentreKind::Fold;
                }
                if ratio > 1.0 {
                    piece = piece.gathered(BOTTOM, ratio);
                }
                if mirror && !folded { piece.copied() } else { piece }
            })
            .collect();
        let mut seams: Vec<Seam> = (0..last as u32)
            .map(|i| join((i, RIGHT), (i + 1, LEFT)))
            .collect();
        if front == CentreKind::Seam {
            seams.push(twin(0, LEFT));
        }
        if back == CentreKind::Seam {
            seams.push(twin(last as u32, RIGHT));
        }
        let darts = panels.iter().filter(|q| q.3).count();
        seams.extend(
            panels
                .iter()
                .enumerate()
                .filter(|(_, q)| q.3)
                .map(|(i, _)| dart(i as u32)),
        );

        let mut dressed = dress(&made, &seams, step);
        let pieces = inputs(&made);
        let looped = check_loops(&pieces, &dressed.meshes, &seams, &dressed.sewing, &dressed.loops, "skirt");
        prop_assert!(looped.rest_off <= 1e-6);
        let found = &dressed.loops;

        if !mirror {
            prop_assert_eq!(found.bands.len(), 0);
            prop_assert_eq!(found.open_chains, 2);
            prop_assert_eq!(found.open_edges as usize, looped.free);
            return Ok(());
        }
        prop_assert_eq!(dressed.sewing.unpaired, 0);
        prop_assert!(dressed.sewing.unsewn.is_empty());
        prop_assert_eq!((found.open_chains, found.open_edges), (0, 0));
        prop_assert_eq!(found.bands.len(), 2);
        prop_assert_eq!(looped.closed, looped.free);

        // Which is the waist: the one with a vertex at the top of the table.
        let worn = worn_meshes(&made, &dressed.meshes);
        let rest: Vec<_> = worn.iter().flat_map(|m| m.rest.iter().copied()).collect();
        let is_waist = |k: usize| found.ring(k).iter().any(|v| rest[(v & !BAND_JUMP) as usize].y == 0.0);
        let (waist, hem) = if is_waist(0) { (0, 1) } else { (1, 0) };
        prop_assert!(is_waist(waist) && !is_waist(hem));

        // The seams crossed: every side seam on both sides of the body, each centre that is
        // not a fold, and on the waist the mouths of the darts on both sides.
        let centres = usize::from(front != CentreKind::Fold) + usize::from(back != CentreKind::Fold);
        prop_assert_eq!(found.jumps(hem), 2 * last + centres);
        prop_assert_eq!(found.jumps(waist), 2 * last + centres + 2 * darts);

        // As long as the paper, both sides of the body.
        let width: f64 = panels.iter().map(|q| q.0).sum();
        let bottom: f64 = panels.iter().map(|q| q.0.hypot(q.2 - q.1)).sum();
        let cord: f64 = panels.iter().map(|q| q.0.hypot(q.2 - q.1) / q.4).sum();
        let near = |stored: f32, mm: f64| (f64::from(stored) - mm).abs() <= 1e-6 * mm;
        prop_assert!(near(found.bands[waist].rest0, 2.0 * width));
        prop_assert!(near(found.bands[waist].rest1, 2.0 * width));
        prop_assert!(near(found.bands[hem].rest0, 2.0 * bottom));
        prop_assert!(near(found.bands[hem].rest1, 2.0 * cord), "{} {}", found.bands[hem].rest1, 2.0 * cord);
        let gathered = panels.iter().any(|q| q.4 > 1.0);
        prop_assert_eq!(found.class[hem] == LoopClass::Cord, gathered);

        // Hung: the waist is high, the hem is not.
        let pose = hung(&worn);
        dressed.loops.classify(&pose);
        let found = &dressed.loops;
        prop_assert!((found.cosine[waist] - 1.0).abs() < 1e-6, "{}", found.cosine[waist]);
        prop_assert!(found.cosine[hem] < -0.2, "{}", found.cosine[hem]);
        prop_assert_eq!(found.class[waist], LoopClass::High);
        prop_assert_eq!(found.class[hem], if gathered { LoopClass::Cord } else { LoopClass::Bare });

        // Packed: a cloth the solver takes, the waist as heavy as the probe made it.
        let plain = packed(&worn, &pose, &dressed.sewing, None);
        let taped = packed(&worn, &pose, &dressed.sewing, Some(found));
        prop_assert_eq!(taped.bands.len(), 1 + usize::from(gathered));
        let mut state = plain.state();
        band_areas(found.ring(waist), found.bands[waist].rest0, BAND_CLOTH_MM, |v, mm2| {
            state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
        });
        for (v, (packed, weighed)) in taped.positions.iter().zip(&state.pos).enumerate() {
            prop_assert_eq!(packed[3].to_bits(), weighed.w.to_bits(), "vertex {}", v);
        }

        // Made again in buffers that held another garment: the same.
        let mut again = dress(&[Made::new(rect(0.0, 0.0, 90.0, 70.0))], &[], step).loops;
        loops(&pieces, &dressed.meshes, &dressed.sewing, &mut again);
        again.classify(&pose);
        prop_assert_eq!(&again, found);
    }
}
