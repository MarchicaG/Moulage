//! A flounce on a garment (M8, `docs/plans/M8-volant.md`, T6): the pairs that sew it on
//! (`sew_attached`), the hinges it has none of (`pack_flounced`) and where it starts
//! (`mou_sim::flounce`), on garments made by hand.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
mod mesh_common;
#[allow(dead_code)]
mod sew_common;

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use glam::{DVec2, DVec3, Vec3};
use mesh_common::outline;
use mou_pattern::flounce::{FlounceInput, FlouncePiece, flounce};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::Place;
use mou_pattern::seams::{Seam, SeamKind, SeamSide};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::NoCollider;
use mou_sim::flounce::{
    Beside, FlounceInput3, FlouncePose, FlounceWorkspace, LAP_MM, leave, place_flounce,
};
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments};
use mou_sim::pack::{
    Flounced, Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack_flounced,
    pack_stiffened,
};
use mou_sim::place::{PlaceError, Placed};
use mou_sim::sew::{ATTACHED, Attach, Loops, SewPiece, Sewing, loops, sew, sew_attached};
use mou_sim::touch::TOUCH_THICKNESS_MM;
use proptest::prelude::*;
use sew_common::bytes;

const STEP_MM: f64 = 15.0;

const RIGHT: u32 = 2;
const LEFT: u32 = 0;
const BOTTOM: u32 = 1;

fn mesh(piece: &PatternPiece, counts: &[u32]) -> SimMesh {
    let input = MeshInput {
        piece,
        counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    };
    let mut out = SimMesh::new();
    mesh_piece(&input, &mut MeshWorkspace::new(), &mut out).expect("a mesh");
    out
}

/// A rectangle: 0 its left side, going down; 1 the bottom; 2 the right side; 3 the top.
fn rect(x: f64, w: f64, h: f64, counts: [u32; 4]) -> (PatternPiece, SimMesh) {
    let p = |x, y| vec![DVec2::new(x, y)];
    let piece = outline(&[p(x, 0.0), p(x, h), p(x + w, h), p(x + w, 0.0)]);
    let mesh = mesh(&piece, &counts);
    (piece, mesh)
}

fn pieces(all: &[(PatternPiece, SimMesh)], copy: bool) -> (Vec<SewPiece<'_>>, Vec<&SimMesh>) {
    all.iter()
        .map(|(outline, mesh)| {
            let piece = SewPiece {
                outline,
                centre: &[],
                gather: &[],
                copy,
            };
            (piece, mesh)
        })
        .unzip()
}

/// The right side of piece 0 with the left of piece 1.
fn side_seam() -> Seam {
    let side = |piece, edge, reversed| SeamSide {
        piece,
        edge,
        reversed,
        twin: false,
    };
    Seam {
        arc: 0,
        curve: 0,
        kind: SeamKind::Join,
        sides: [side(0, RIGHT, false), side(1, LEFT, true)],
        label: 0,
        len_mm: [f64::NAN; 2],
        fullness: [1.0; 2],
        run: 0,
    }
}

fn attach(edge: u32, to: (u32, u32), first: u32, reversed: bool) -> Attach {
    Attach {
        piece: 2,
        edge,
        to_piece: to.0,
        to_edge: to.1,
        to_place: Place::default(),
        first,
        reversed,
    }
}

/// Front, back and a strip of `n` segments along its top, sewn on.
fn dressed(n: u32) -> [(PatternPiece, SimMesh); 3] {
    [
        rect(0.0, 300.0, 300.0, [20; 4]),
        rect(300.0, 300.0, 300.0, [20; 4]),
        rect(700.0, 15.0 * f64::from(n), 60.0, [4, n, 4, n]),
    ]
}

/// The class of every vertex under the pairs of `sewing`: the lowest vertex it is sewn to.
fn classes(sewing: &Sewing) -> Vec<u32> {
    let mut class: Vec<u32> = (0..sewing.vertices).collect();
    loop {
        let mut changed = false;
        for l in sewing.pair_links() {
            let low = class[l.a as usize].min(class[l.b as usize]);
            for v in [l.a, l.b] {
                changed |= class[v as usize] != low;
                class[v as usize] = low;
            }
        }
        if !changed {
            return class;
        }
    }
}

#[test]
fn with_nothing_attached_the_bytes_are_those_of_sew() {
    for copy in [false, true] {
        let all = dressed(8);
        let (pieces, meshes) = pieces(&all, copy);
        let (mut plain, mut attached) = (Sewing::new(), Sewing::new());
        sew(&pieces, &meshes, &[side_seam()], &mut plain);
        sew_attached(&pieces, &meshes, &[side_seam()], &[], &mut attached);
        assert!(plain.pairs > 0);
        assert_eq!(bytes(&plain), bytes(&attached));
    }
}

proptest! {
    /// A strip on a part of a hem or of one side of a seam, either way round, with its copy or
    /// without: the pairs are those of the two edges, each once; a class has one vertex of the strip
    /// at most, and the vertex of the garment it is sewn to with all that is sewn to that.
    #[test]
    fn a_part_of_an_edge_is_sewn_vertex_for_vertex(
        n in 1_u32..=20,
        at in 0.0..=1.0_f64,
        reversed in any::<bool>(),
        copy in any::<bool>(),
        in_seam in any::<bool>(),
        twice in any::<bool>(),
    ) {
        let all = dressed(n);
        let (pieces, meshes) = pieces(&all, copy);
        #[allow(clippy::cast_sign_loss)]
        let low = (at * f64::from(20 - n)).round() as u32;
        let first = if reversed { low + n } else { low };
        let edge = if in_seam { RIGHT } else { BOTTOM };
        let one = attach(BOTTOM, (0, edge), first, reversed);
        // The same edge given twice is sewn once.
        let attached = vec![one; 1 + usize::from(twice)];
        let mut bare = Sewing::new();
        sew(&pieces, &meshes, &[side_seam()], &mut bare);
        let mut sewing = Sewing::new();
        sew_attached(&pieces, &meshes, &[side_seam()], &attached, &mut sewing);
        prop_assert_eq!(sewing.unpaired, 0);

        let mut expected = BTreeSet::new();
        for (own, to) in [
            (sewing.piece_first[2], sewing.piece_first[0]),
            (sewing.copy_first[2], sewing.copy_first[0]),
        ].into_iter().take(1 + usize::from(copy)) {
            for k in 0..=n {
                let j = if reversed { first - k } else { first + k };
                let own = own + meshes[2].edge(BOTTOM as usize)[k as usize];
                let to = to + meshes[0].edge(edge as usize)[j as usize];
                expected.insert((own.min(to), own.max(to)));
            }
        }
        let on: Vec<(u32, u32)> = sewing.links.iter().zip(&sewing.source)
            .filter(|&(_, &s)| s == ATTACHED).map(|(l, _)| (l.a, l.b)).collect();
        prop_assert_eq!(on.len(), expected.len(), "a pair twice");
        prop_assert_eq!(&on.into_iter().collect::<BTreeSet<_>>(), &expected);
        let once: BTreeSet<_> = sewing.pair_links().iter().map(|l| (l.a, l.b)).collect();
        prop_assert_eq!(once.len(), sewing.pair_links().len());
        // The seams of the garment are as before.
        prop_assert_eq!(sewing.pairs, bare.pairs + expected.len() as u32);

        let (class, before) = (classes(&sewing), classes(&bare));
        let strip = sewing.piece_first[2]..sewing.vertices;
        for &(a, b) in &expected {
            let (own, to) = if strip.contains(&b) { (b, a) } else { (a, b) };
            let mates = |of: &[u32], v: u32| -> BTreeSet<u32> {
                (0..sewing.vertices).filter(|&u| of[u as usize] == of[v as usize]).collect()
            };
            let mut all = mates(&before, to);
            all.insert(own);
            prop_assert_eq!(mates(&class, own), all);
        }
    }

    /// Whatever it names, an attachment that has nothing to be sewn to is counted, and the garment
    /// is sewn as without it.
    #[test]
    fn a_bad_attachment_is_counted(
        piece in 0_u32..6,
        edge in 0_u32..6,
        to in (0_u32..6, 0_u32..6),
        half in any::<bool>(),
        place_copy in any::<bool>(),
        first in 0_u32..30,
        reversed in any::<bool>(),
        copy in any::<bool>(),
    ) {
        let all = dressed(9);
        let (pieces, meshes) = pieces(&all, copy);
        let mut one = attach(edge, to, first, reversed);
        one.piece = piece;
        one.to_place = Place { copy: place_copy, half };
        let mut sewing = Sewing::new();
        sew_attached(&pieces, &meshes, &[], &[one], &mut sewing);
        let some = sewing.source.contains(&ATTACHED);
        // Nothing in the table is unfolded here: only the pieces and their copies are there.
        let n = |p: u32, e: u32| all.get(p as usize)
            .filter(|_| e < 4).map(|(_, m)| m.edge(e as usize).len() as u32 - 1);
        let fits = match (n(piece, edge), n(to.0, to.1)) {
            (Some(own), Some(host)) if !half && (copy || !place_copy) => {
                if reversed { first >= own && first <= host } else { first + own <= host }
            }
            _ => false,
        };
        // An edge sewn to itself, vertex on vertex, has no pair and nothing missing.
        if !fits {
            prop_assert!(!some && sewing.unpaired == 1, "{:?}", one);
        } else if piece != to.0 {
            prop_assert!(some && sewing.unpaired == 0, "{:?}", one);
        }
    }
}

#[test]
fn a_hem_with_a_flounce_is_no_less_a_border() {
    // Two pieces sewn along a side, with their copies, and a strip on the hem of one.
    let all = dressed(20);
    let (pieces, meshes) = pieces(&all, true);
    let mut sewing = Sewing::new();
    sew(&pieces, &meshes, &[side_seam()], &mut sewing);
    let mut before = Loops::new();
    loops(&pieces[..2], &meshes[..2], &sewing, &mut before);
    let on = [attach(BOTTOM, (0, BOTTOM), 20, true)];
    sew_attached(&pieces, &meshes, &[side_seam()], &on, &mut sewing);
    let mut after = Loops::new();
    loops(&pieces[..2], &meshes[..2], &sewing, &mut after);
    // One loop round each half of the garment.
    assert_eq!((before.bands.len(), before.open_edges), (2, 0));
    // All but its buffers.
    assert_eq!(before.bands, after.bands);
    assert_eq!(before.vertices, after.vertices);
    assert_eq!(before.edge_mm, after.edge_mm);
    assert_eq!(before.inside, after.inside);
    assert_eq!(before.class, after.class);
    assert_eq!(after.open_edges, 0);
}

fn packed(meshes: &[&SimMesh], sewing: &Sewing, flounce_first: Option<u32>) -> Garment {
    let packs: Vec<PackPiece<'_>> = meshes
        .iter()
        .zip(0..)
        .map(|(mesh, piece)| PackPiece { mesh, piece })
        .collect();
    // Every vertex where it is sewn, so that no seam starts apart.
    let positions = vec![Vec3::ZERO; sewing.vertices as usize];
    let input = PackInput {
        pieces: &packs,
        positions: Positions::F32(&positions),
        metric0: Metric::Paper,
        links: &sewing.links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_NONE,
    };
    let times = vec![1.0; sewing.vertices as usize];
    let (mut ws, mut out) = (PackWorkspace::new(), Garment::new());
    match flounce_first {
        Some(first) => {
            let flounce = Some(Flounced {
                first,
                in_seam: false,
            });
            pack_flounced(&input, &Loops::new(), &times, flounce, &mut ws, &mut out)
        }
        None => pack_stiffened(&input, &Loops::new(), &times, &mut ws, &mut out),
    }
    .expect("a garment");
    out
}

#[test]
fn no_hinge_goes_across_the_attachment() {
    // The strip in the side seam, and a second strip sewn to the end of the first.
    let mut all = dressed(12).to_vec();
    all.push(rect(1000.0, 90.0, 60.0, [4, 6, 4, 6]));
    let (pieces, meshes) = pieces(&all, false);
    let mut between = attach(LEFT, (2, RIGHT), 4, true);
    between.piece = 3;
    let on = [attach(BOTTOM, (0, RIGHT), 3, false), between];
    let mut sewing = Sewing::new();
    sew_attached(&pieces, &meshes, &[side_seam()], &on, &mut sewing);
    assert_eq!(sewing.unpaired, 0);
    let first = sewing.piece_first[2];
    let second = sewing.piece_first[3];
    let (all, own) = (
        packed(&meshes, &sewing, None),
        packed(&meshes, &sewing, Some(first)),
    );
    // Between which of garment, first and second strip each hinge goes.
    let count = |g: &Garment, want: [u32; 2]| {
        let part = |v: u32| u32::from(v >= first) + u32::from(v >= second);
        (g.hinges.iter())
            .filter(|h| {
                let far = [h.v[2], h.v[3]].map(part);
                [far[0].min(far[1]), far[0].max(far[1])] == want
            })
            .count()
    };
    assert!(count(&all, [0, 1]) > 0, "the seam is one that has hinges");
    assert_eq!(count(&own, [0, 1]), 0);
    assert_eq!(count(&own, [0, 2]), 0);
    for kept in [[0, 0], [1, 1], [2, 2], [1, 2]] {
        assert_eq!(count(&own, kept), count(&all, kept), "{kept:?}");
        assert!(count(&own, kept) > 0, "{kept:?}");
    }
    // Past the last vertex there is no flounce.
    let none = packed(&meshes, &sewing, Some(sewing.vertices));
    assert_eq!(none.bytes().all(), all.bytes().all());
}

/// A ring of the flounce for `len_mm` of line, and its mesh with `n` segments along the line.
fn ring(
    len_mm: f64,
    tapered: [bool; 2],
    (depth_mm, fullness): (f64, f64),
) -> (FlouncePiece, SimMesh, usize) {
    let mut piece = FlouncePiece::new();
    let input = FlounceInput {
        stretches_mm: &[len_mm],
        closed: false,
        tapered,
        depth_mm,
        fullness,
        sheet_mm: DVec2::new(811.0, 1159.0),
    };
    flounce(&input, &mut piece).expect("a flounce");
    let part = piece.parts()[0].clone();
    let mut outline = PatternPiece::new();
    piece.outline(0, &mut outline);
    let n = segments(part.len_mm, STEP_MM);
    let [end, outer, start] = piece.far_mm(0).map(|mm| segments(mm, STEP_MM));
    let mesh = mesh(&outline, &[n, end, outer, start]);
    (piece, mesh, n as usize)
}

proptest! {
    /// On a hem that goes up and down and in and out, and in a side seam that bends, a ring starts
    /// on its line to the bit, finite, and crosses nothing of itself.
    #[test]
    fn a_ring_starts_with_nothing_crossed(
        len_mm in 160.0..900.0_f64,
        depth_mm in 50.0..150.0_f64,
        fullness in 1.5..3.0_f64,
        radius in 150.0..600.0_f64,
        waves in 1.0..6.0_f64,
        up in 0.0..25.0_f64,
        out in 0.0..20.0_f64,
        phase in 0.0..TAU,
        fin in any::<bool>(),
        tapered: [bool; 2],
    ) {
        let (piece, mesh, n) = ring(len_mm, tapered, (depth_mm, fullness));
        let pitch = piece.parts()[0].len_mm / n as f64;
        let line: Vec<DVec3> = (0..=n).map(|k| {
            let t = k as f64 * pitch / radius;
            let wave = t * waves + phase;
            let r = radius + out * wave.cos();
            DVec3::new(r * t.sin(), up * wave.sin(), r * t.cos())
        }).collect();
        // The cloth above the hem, a little wider than upright.
        let beside: Vec<Beside> = line.windows(2).map(|w| {
            let mid = w[0].midpoint(w[1]);
            let inward = -DVec3::new(mid.x, 0.0, mid.z).normalize();
            Beside::of(w[0], w[1], mid + DVec3::Y * 15.0 + inward * 2.0).expect("a triangle")
        }).collect();
        let pose = if fin { FlouncePose::Fin { lean_deg: 30.0 } } else { FlouncePose::Beyond };
        let (mut work, mut leaves) = (Vec::new(), Vec::new());
        leave(pose, &line, &beside, (false, depth_mm), &mut work, &mut leaves);
        prop_assert!(leaves.iter().all(|d| (d.length() - 1.0).abs() < 1e-9));
        let input = FlounceInput3 {
            mesh: &mesh,
            centre: piece.at(0, 0.0, -piece.radius_mm),
            radius_mm: piece.radius_mm,
            line: &line,
            leaves: &leaves,
        };
        let mut placed = Placed::default();
        let stats = place_flounce(&input, &NoCollider, &mut FlounceWorkspace::new(), &mut placed)
            .expect("a pose");
        prop_assert_eq!(stats.crossed, 0);
        prop_assert_eq!(placed.positions.len(), mesh.rest.len());
        prop_assert_eq!(placed.metric0.len(), mesh.triangles.len());
        for (&v, at) in mesh.edge(0).iter().zip(&line) {
            prop_assert_eq!(
                placed.positions[v as usize].map(f32::to_bits),
                at.as_vec3().to_array().map(f32::to_bits)
            );
        }
        // Every triangle has an area to grow from.
        for [uu, uv, vv] in &placed.metric0 {
            prop_assert!(uu * vv - uv * uv > 0.0);
        }
    }
}

#[test]
fn what_is_no_ring_is_refused() {
    let (piece, mesh, n) = ring(400.0, [false; 2], (80.0, 2.0));
    let line: Vec<DVec3> = (0..=n).map(|k| DVec3::X * 15.0 * k as f64).collect();
    let leaves = vec![DVec3::NEG_Y; n + 1];
    let input = FlounceInput3 {
        mesh: &mesh,
        centre: piece.at(0, 0.0, -piece.radius_mm),
        radius_mm: piece.radius_mm,
        line: &line,
        leaves: &leaves,
    };
    let mut ws = FlounceWorkspace::new();
    let mut place = |input: &FlounceInput3<'_>| {
        let mut out = Placed::default();
        let done = place_flounce(input, &NoCollider, &mut ws, &mut out);
        assert_eq!(done.is_err(), out.positions.is_empty());
        done
    };
    assert_eq!(place(&input).expect("a pose").crossed, 0);
    let short = FlounceInput3 {
        line: &line[1..],
        ..input
    };
    assert!(matches!(place(&short), Err(PlaceError::Mismatch)));
    let empty = SimMesh::new();
    let none = FlounceInput3 {
        mesh: &empty,
        ..input
    };
    assert!(matches!(place(&none), Err(PlaceError::Mismatch)));
    let far = vec![DVec3::NAN; n + 1];
    let lost = FlounceInput3 {
        line: &far,
        ..input
    };
    assert!(place(&lost).is_err());
    // A triangle with no area has no way out of the cloth.
    assert!(Beside::of(DVec3::ZERO, DVec3::X, DVec3::X * 2.0).is_none());
    assert!(Beside::of(DVec3::ZERO, DVec3::ZERO, DVec3::Y).is_none());
}

/// An opening at angle 0 of a circle of radius `radius` round a neck: a line of `n` segments that ends
/// where it starts, and the cloth beside each, which goes down and out from it by `slope` degrees.
fn opening(radius: f64, slope: f64, n: u32) -> (Vec<DVec3>, Vec<Beside>) {
    let at = |k: u32| {
        let turn = TAU * f64::from(k) / f64::from(n);
        DVec3::new(turn.sin(), 0.0, turn.cos())
    };
    let (sin, cos) = slope.to_radians().sin_cos();
    let line = (0..=n).map(|k| radius * at(k)).collect();
    let beside = (0..n).map(|k| {
        let out = (at(k) + at(k + 1)).normalize();
        Beside {
            away: DVec3::Y * sin - out * cos,
            normal: DVec3::Y * cos + out * sin,
        }
    });
    (line, beside.collect())
}

/// The direction of every row of a flounce 80 mm deep in `pose`.
fn rows(pose: FlouncePose, line: &[DVec3], beside: &[Beside], closed: bool) -> Vec<DVec3> {
    let mut out = Vec::new();
    leave(
        pose,
        line,
        beside,
        (closed, 80.0),
        &mut Vec::new(),
        &mut out,
    );
    out
}

proptest! {
    /// Where the two ends of an open line meet, the rows of the flounce there are lapped: each past the
    /// other, and the first over the last by a thickness from the first row of the mesh on. The first
    /// is over it on the right side of the cloth, whichever way the flounce leaves the line.
    #[test]
    fn the_two_free_ends_of_a_flounce_start_lapped(
        radius in 60.0_f64..200.0,
        slope in 20.0_f64..80.0,
        pose in prop_oneof![
            Just(FlouncePose::Beyond),
            (-60.0_f64..=-30.0).prop_map(|lean_deg| FlouncePose::Fin { lean_deg }),
            Just(FlouncePose::Fin { lean_deg: 30.0 }),
        ],
    ) {
        let (line, beside) = opening(radius, slope, 32);
        let dirs = rows(pose, &line, &beside, false);
        let (first, last) = (dirs[0], dirs[32]);
        prop_assert!((first.length() - 1.0).abs() < 1e-9 && (last.length() - 1.0).abs() < 1e-9);
        // The line goes through the opening along x.
        let row = 13.0;
        prop_assert!((last - first).x * row > f64::from(TOUCH_THICKNESS_MM), "{first} {last}");
        let over = (first - last).dot(beside[0].normal);
        prop_assert!(over > 0.0, "{over}");
        let up = last.cross(DVec3::X).normalize();
        prop_assert!((first.dot(up) * row).abs() > f64::from(TOUCH_THICKNESS_MM), "{first} {last}");
    }

    /// Two ends that do not meet are both as they were, and of a line whose ends do only the rows by
    /// the opening move: the others are those of the closed line, to the bit.
    #[test]
    fn only_the_rows_by_an_opening_are_lapped(radius in 100.0_f64..200.0, slope in 20.0_f64..80.0) {
        let pose = FlouncePose::Fin { lean_deg: -60.0 };
        let (line, beside) = opening(radius, slope, 40);
        // An opening a segment wide: the ends are farther apart than those of one that is shut.
        let wide = rows(pose, &line[..40], &beside[..39], false);
        prop_assert!((wide[0].y - wide[39].y).abs() < 1e-9, "one end over the other");
        let shut = rows(pose, &line, &beside, false);
        let closed = rows(pose, &line[..40], &beside, true);
        let near = LAP_MM / (TAU * radius / 40.0);
        for k in 0..=40_u32 {
            let from_end = f64::from(k.min(40 - k));
            if from_end > near + 3.0 {
                prop_assert_eq!(shut[k as usize], closed[k as usize], "row {}", k);
            }
        }
    }
}

/// A flounce all round a neckline that opens crosses nothing where it starts, lapped as it is.
#[test]
fn a_lapped_flounce_starts_clear() {
    let round = 420.0;
    let (piece, mesh, n) = ring(round, [false; 2], (80.0, 2.0));
    for lean_deg in [-60.0, -30.0] {
        let (line, beside) = opening(round / TAU, 40.0, u32::try_from(n).expect("few"));
        let input = FlounceInput3 {
            mesh: &mesh,
            centre: piece.at(0, 0.0, -piece.radius_mm),
            radius_mm: piece.radius_mm,
            line: &line,
            leaves: &rows(FlouncePose::Fin { lean_deg }, &line, &beside, false),
        };
        let mut placed = Placed::default();
        let stats = place_flounce(
            &input,
            &NoCollider,
            &mut FlounceWorkspace::new(),
            &mut placed,
        )
        .expect("a pose");
        assert_eq!(stats.crossed, 0, "{lean_deg}");
    }
}
