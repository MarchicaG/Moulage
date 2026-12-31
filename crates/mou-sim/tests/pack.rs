//! The garment packed for the GPU (M4-T06): the layouts of the renderer and of the solver
//! byte for byte, at most eight storage buffers per pass, the same bytes as the stand-ins
//! of the reference solver (and the same motion after ten substeps), a garment of several
//! pieces the solver accepts, the same bytes twice.

// Floats are compared to the bit here: the same bytes is the point.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

mod cpu_common;
#[allow(dead_code)]
mod mesh_common;

use std::mem::{offset_of, size_of};

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3, Vec3};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_sim::color::{ColorError, ColorOrder, ROUNDS_COMPACT, ROUNDS_NONE, reverse_groups};
use mou_sim::cpu::{
    ClothBuffers, Fabric, Hinge, Link, NoCollider, Settings, State, TriRest, Uniforms, step,
};
use mou_sim::cross::weld_classes;
use mou_sim::mesh::{self, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece};
use mou_sim::pack::{
    Buffer, Garment, MAX_STORAGE_BUFFERS, Metric, NORMAL_FALLBACK, PASSES, PackError, PackInput,
    PackPiece, PackWorkspace, Positions, RestVertex, TOUCH_PASSES, pack, pack_touch, uniform_bytes,
    vertex_bases, write_normals,
};
use mou_sim::touch::{EDGE_RINGS, Near, SKIP_RINGS, skip_rows};
use proptest::prelude::*;

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

/// Nodal areas are summed in `f64` and stored as `f32` inverses: how far their sum may be
/// from the area of the garment, relative.
const AREA_TOL: f64 = 1e-6;

/// How far the strip solved with another order of the colours may be, after ten substeps
/// (1/60 s, a free fall of 1.4 mm), from the one solved with the order of the stand-ins, mm.
/// Not a rounding: ten substeps do not converge on calico, and what is left depends on the
/// order (M4-T05). Measured: 0.33 mm (squares cut the same way) and 0.41 mm (chequerboard)
/// with the colours descending; under 0.0001 mm after two rounds, which on a plain lattice
/// give back nearly the colours of first fit.
const VARIANT_TOL_MM: f32 = 1.0;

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

fn packed(input: &PackInput<'_>) -> Garment {
    let mut garment = Garment::new();
    pack(input, &mut PackWorkspace::new(), &mut garment).expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    garment
}

/// The fabric of the pieces laid flat at `z = 0`, weft along x and warp along y.
fn flat(pieces: &[PackPiece<'_>]) -> Vec<Vec3> {
    pieces
        .iter()
        .flat_map(|p| &p.mesh.fabric)
        .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
        .collect()
}

#[test]
fn the_layouts_are_those_of_the_renderer_and_of_the_solver() {
    // `mou_render::cloth::ClothRest`: uv at 0 (`Float32x2`), piece at 8 (`Uint32`), 16 bytes.
    assert_eq!(size_of::<RestVertex>(), 16);
    assert_eq!(offset_of!(RestVertex, uv), 0);
    assert_eq!(offset_of!(RestVertex, piece), 8);
    assert_eq!(size_of::<TriRest>(), 32);
    assert_eq!(size_of::<Hinge>(), 32);
    assert_eq!(size_of::<Link>(), 16);

    let sheet = Sheet::new(3, 2, 10.0, Diagonals::Same);
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 7,
    }];
    let positions: Vec<Vec3> = (0..12).map(|i| Vec3::new(i as f32, 2.0, -3.5)).collect();
    let links = [Link {
        a: 0,
        b: 11,
        rest0: 4.0,
        rest1: 0.0,
    }];
    let garment = packed(&input(&pieces, &positions, &links));
    let bytes = garment.bytes();
    let (n, t) = (12, 12);
    let hinges = garment.hinges.len();
    assert_eq!(hinges, (3 * t - 10) / 2, "inner edges");
    let lengths = [
        16 * n,
        16 * n,
        16 * n,
        12 * t,
        32 * t,
        4 * t,
        4 * (n + 1),
        12 * t,
        32 * hinges,
        4 * (n + 1),
        16 * hinges,
        16,
        // No tape: neither `bands` nor `band_vertices` (M4-T06b).
        0,
        0,
    ];
    assert_eq!(bytes.all().map(<[u8]>::len), lengths);

    // Vertex 5 (lattice point (1, 1), six triangles of 50 mm²: a nodal area of 100 mm²).
    let f = |x: f32| x.to_le_bytes();
    let u = |x: u32| x.to_le_bytes();
    assert_eq!(
        bytes.positions[16 * 5..16 * 6],
        [f(5.0), f(2.0), f(-3.5), f(0.01)].concat()
    );
    assert_eq!(
        bytes.rest[16 * 5..16 * 6],
        [f(10.0), f(10.0), u(7), u(0)].concat()
    );
    assert_eq!(bytes.indices[..12], [u(0), u(1), u(5)].concat());
    // Triangle 0: edges (10, 0) and (10, 10); the inverse of [[10, 10], [0, 10]].
    assert_eq!(
        bytes.tri_rest[..32],
        [
            f(0.1),
            f(-0.1),
            f(-0.0),
            f(0.1),
            f(1.0),
            f(0.0),
            f(1.0),
            f(0.02)
        ]
        .concat()
    );
    assert_eq!(bytes.links, [u(0), u(11), f(4.0), f(0.0)].concat());
    assert_eq!(garment.link_colors, [0, 1]);
    assert_eq!(garment.link_source, [0]);
    assert_eq!(garment.vertex_base, [0, 12]);
    assert_eq!(garment.triangle_base, [0, 12]);

    let uniforms = Uniforms::new(&Fabric::TELA, &Settings::default());
    assert_eq!(uniform_bytes(&uniforms).len(), 64);
}

#[test]
fn no_pass_binds_more_than_eight_storage_buffers() {
    // What `cpu.rs` says of each of its passes, and the normals.
    let counts = [
        ("predict", 3),
        ("strain", 5),
        ("strain_gather", 6),
        ("bend", 5),
        ("apply", 3),
        ("links", 3),
        ("bands", 5),
        ("collide", 2),
        ("velocity", 2),
        ("weld_speeds", 3),
        ("mirror", 3),
        ("normals", 5),
    ];
    assert_eq!(PASSES.len(), counts.len());
    for (pass, (name, count)) in PASSES.iter().zip(counts) {
        assert_eq!(pass.name, name);
        let mut bound: Vec<Buffer> = pass.reads.iter().chain(pass.writes).copied().collect();
        bound.sort_unstable_by_key(|b| *b as u8);
        bound.dedup();
        assert_eq!(pass.storage_buffers(), bound.len(), "{name}");
        assert_eq!(bound.len(), count, "{name}");
        assert!(bound.len() <= MAX_STORAGE_BUFFERS, "{name}");
        assert!(!pass.writes.is_empty(), "{name} writes nothing");
    }
    // A buffer written by nobody is one the packing fills; the state is written by a pass.
    for state in [
        Buffer::Pos,
        Buffer::Vel,
        Buffer::Disp,
        Buffer::Delta,
        Buffer::Normals,
    ] {
        assert!(
            PASSES.iter().any(|p| p.writes.contains(&state)),
            "{state:?}"
        );
    }
}

/// The passes of the contact of cloth on cloth (AC-D16) bind what their shaders declare,
/// eight storage buffers at most, and every buffer they read that the packing does not
/// fill is written by one of them.
#[test]
fn no_pass_of_the_contact_binds_more_than_eight_storage_buffers() {
    let counts = [
        ("touch_items", 6),
        ("cells_count", 2),
        ("cells_scan", 2),
        ("cells_fill", 3),
        ("touch_sorted", 3),
        ("near", 8),
        ("near_edges", 7),
        ("touch", 6),
        ("touch_edges", 5),
        ("apply_touch", 4),
        ("finish", 5),
    ];
    assert_eq!(TOUCH_PASSES.len(), counts.len());
    for (pass, (name, count)) in TOUCH_PASSES.iter().zip(counts) {
        assert_eq!(pass.name, name);
        let mut bound: Vec<Buffer> = pass.reads.iter().chain(pass.writes).copied().collect();
        bound.sort_unstable_by_key(|b| *b as u8);
        bound.dedup();
        assert_eq!(pass.storage_buffers(), bound.len(), "{name}");
        assert_eq!(bound.len(), count, "{name}");
        assert!(bound.len() <= MAX_STORAGE_BUFFERS, "{name}");
        assert!(!pass.writes.is_empty(), "{name} writes nothing");
    }
    for made in [
        Buffer::Items,
        Buffer::Cells,
        Buffer::CellItems,
        Buffer::BlockSums,
        Buffer::Near,
        Buffer::EdgeNear,
        Buffer::Push,
        Buffer::Balls,
        Buffer::BallsSorted,
    ] {
        assert!(
            TOUCH_PASSES.iter().any(|p| p.writes.contains(&made)),
            "{made:?}"
        );
    }
    // The three the packing fills are written by no pass.
    for packed in [
        Buffer::TouchSkipOffsets,
        Buffer::TouchSkipEntries,
        Buffer::EdgeEnds,
    ] {
        assert!(
            TOUCH_PASSES.iter().all(|p| !p.writes.contains(&packed)),
            "{packed:?}"
        );
    }
}

/// What the lists of the contact of `garment` must be: the rows are sorted, hold the
/// triangles round the welded class of the vertex and round its neighbours, and the
/// relation is symmetric; the edges are every side of a triangle once, in order, with the
/// classes of their ends. `Err` says what is wrong.
fn check_touch(garment: &Garment) -> Result<(), String> {
    let n = garment.vertex_count();
    let mut weld = Vec::new();
    weld_classes(n, &garment.links, &mut weld);
    let offsets = &garment.touch_skip_offsets;
    let entries = &garment.touch_skip_entries;
    if offsets.len() != n + 1 || offsets[0] != 0 || offsets[n] as usize != entries.len() {
        return Err("offsets".into());
    }
    let row = |v: usize| &entries[offsets[v] as usize..offsets[v + 1] as usize];
    let round = |v: usize| {
        let range = garment.vert_tri_offsets[v] as usize..garment.vert_tri_offsets[v + 1] as usize;
        garment.vert_tri_entries[range].iter().map(|c| c / 3)
    };
    let triangles = garment.triangle_count() as u32;
    for v in 0..n {
        let mine = row(v);
        if !mine.windows(2).all(|w| w[0] < w[1]) || mine.iter().any(|&t| t >= triangles) {
            return Err(format!("row {v} is not increasing triangles"));
        }
        // The class and its ring: every triangle round a vertex welded to `v`, and round
        // each corner of those.
        for m in (0..n).filter(|&m| weld[m] == weld[v]) {
            for t in round(m) {
                for &x in &garment.indices[3 * t as usize..3 * t as usize + 3] {
                    if let Some(missing) =
                        round(x as usize).find(|u| mine.binary_search(u).is_err())
                    {
                        return Err(format!("row {v} lacks triangle {missing} of its ring"));
                    }
                }
            }
        }
        // Symmetric: a triangle is in the row of `v` through a corner whose own row has
        // every triangle round `v`.
        for &t in mine {
            let back = garment.indices[3 * t as usize..3 * t as usize + 3]
                .iter()
                .any(|&u| round(v).all(|own| row(u as usize).binary_search(&own).is_ok()));
            if !back {
                return Err(format!("triangle {t} in row {v}, not the other way"));
            }
        }
    }
    // The edges: every side of a triangle, once, in order, with the classes of the ends.
    let mut sides: Vec<[u32; 2]> = garment
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
        .map(|[a, b]| [a.min(b), a.max(b)])
        .collect();
    sides.sort_unstable();
    sides.dedup();
    if garment.edge_ends.len() != sides.len() {
        return Err("edge count".into());
    }
    for (edge, side) in garment.edge_ends.iter().zip(&sides) {
        let [a, b, class_a, class_b] = *edge;
        if [a, b] != *side || class_a != weld[a as usize] || class_b != weld[b as usize] {
            return Err(format!("edge {edge:?} against {side:?}"));
        }
    }
    Ok(())
}

/// The lists of the contact on the garment of several pieces (AC-T04): every buffer of
/// today keeps its bytes; the rows are those of the oracle (`touch::skip_rows`) to the
/// entry and the edges those of `Near::watch_edges` in its order; the same bytes from a
/// workspace and a garment that held another; and packing again empties them.
#[test]
fn the_lists_of_the_contact_are_those_of_the_oracle() {
    let (meshes, links) = garment_parts();
    let pieces = pieces_of(&meshes);
    let start = flat(&pieces);
    let input = input(&pieces, &start, &links);
    let plain = packed(&input);
    assert!(!plain.touches());
    assert!(plain.touch_bytes().all().iter().all(|b| b.is_empty()));

    let mut ws = PackWorkspace::new();
    let mut garment = plain.clone();
    pack_touch(&mut ws, &mut garment).expect("the lists");
    assert!(garment.touches());
    assert_eq!(garment.bytes().all(), plain.bytes().all());
    // Nothing but the three changed.
    let mut stripped = garment.clone();
    stripped.touch_skip_offsets.clear();
    stripped.touch_skip_entries.clear();
    stripped.edge_ends.clear();
    assert_eq!(stripped, plain);
    check_touch(&garment).expect("the lists of a garment");

    let n = garment.vertex_count();
    let mut weld = Vec::new();
    weld_classes(n, &garment.links, &mut weld);
    assert!(
        (0..n).any(|v| weld[v] as usize != v),
        "the garment has seams"
    );
    let (mut offsets, mut entries) = (Vec::new(), Vec::new());
    skip_rows(
        &garment.cloth(),
        &weld,
        SKIP_RINGS,
        &mut offsets,
        &mut entries,
    );
    assert_eq!(garment.touch_skip_offsets, offsets);
    assert_eq!(garment.touch_skip_entries, entries);
    let mut near = Near::new(n);
    near.watch_edges(&garment.cloth(), &weld, EDGE_RINGS);
    assert_eq!(near.edges(), garment.edge_ends.len());
    for (e, edge) in garment.edge_ends.iter().enumerate() {
        assert_eq!(near.edge_ends(e), [edge[0], edge[1]]);
    }
    // The rows of a seam are wider than those of open cloth: a vertex of the seam has the
    // triangles of both sides.
    let row_len = |v: usize| garment.touch_skip_offsets[v + 1] - garment.touch_skip_offsets[v];
    let sewn = (0..n).find(|&v| weld[v] as usize != v).expect("a seam");
    assert_eq!(row_len(sewn), row_len(weld[sewn] as usize));

    // From buffers that held another garment, and again: the same bytes.
    let sheet = mesh_of(&Sheet::new(7, 5, 10.0, Diagonals::Alternate));
    let other_pieces = [PackPiece {
        mesh: &sheet,
        piece: 0,
    }];
    let mut again = Garment::new();
    pack(
        &self::input(&other_pieces, &flat(&other_pieces), &[]),
        &mut ws,
        &mut again,
    )
    .expect("a garment");
    pack_touch(&mut ws, &mut again).expect("the lists");
    check_touch(&again).expect("the lists of a sheet");
    pack(&input, &mut ws, &mut again).expect("a garment");
    assert!(!again.touches(), "packing again leaves no list");
    assert_eq!(again, plain);
    pack_touch(&mut ws, &mut again).expect("the lists");
    assert_eq!(again.touch_bytes().all(), garment.touch_bytes().all());
    pack_touch(&mut ws, &mut again).expect("the lists");
    assert_eq!(again, garment);
}

/// The strip of the measurements of T05 (550 mm, step 10 mm) with seam pairs and a cord:
/// every buffer of the stand-ins byte for byte, and the same positions and velocities to the
/// bit after ten substeps of the reference solver. The colours are in the same order: no
/// tolerance is needed.
#[test]
#[allow(clippy::too_many_lines)]
fn a_strip_is_the_one_of_the_stand_ins_to_the_byte() {
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        let sheet = Sheet::new(6, 55, 10.0, diagonals);
        let n = sheet.vertex_count() as u32;
        // Pairs along the two long sides (a tube), and a vertex in four cords: none where a
        // pair ends, which the garment would solve once more and the stand-ins do not.
        let mut links: Vec<Link> = (5..50)
            .map(|j| Link {
                a: sheet.index(0, j) as u32,
                b: sheet.index(6, j) as u32,
                rest0: 60.0,
                rest1: 0.0,
            })
            .collect();
        for b in [n - 1, n - 3, 10, 20] {
            links.push(Link {
                a: sheet.index(0, 2) as u32,
                b,
                rest0: 25.0,
                rest1: 12.5,
            });
        }
        let theirs = ClothBuffers::build(&sheet.xy, &sheet.tris, &links).expect("few colours");
        let mesh = mesh_of(&sheet);
        let pieces = [PackPiece {
            mesh: &mesh,
            piece: 0,
        }];
        let start = sheet.upright();
        let mine = packed(&input(&pieces, &start, &links));

        assert_eq!(mine.indices, theirs.tris);
        assert_eq!(mine.tri_rest, theirs.tri_rest);
        assert_eq!(mine.tri_order, theirs.tri_order);
        assert_eq!(mine.tri_colors, theirs.tri_colors);
        assert_eq!(mine.vert_tri_offsets, theirs.vert_tri_offsets);
        assert_eq!(mine.vert_tri_entries, theirs.vert_tri_entries);
        assert_eq!(mine.hinges, theirs.hinges);
        assert_eq!(mine.vert_hinge_offsets, theirs.vert_hinge_offsets);
        assert_eq!(mine.vert_hinge_entries, theirs.vert_hinge_entries);
        assert_eq!(mine.links, theirs.links);
        assert_eq!(mine.link_colors, theirs.link_colors);
        assert!(mine.link_colors.len() > 3, "a vertex in four links");

        let mut their_state = State::new(&start, &theirs.inv_area);
        let mut my_state = mine.state();
        assert_eq!(my_state, their_state);
        for i in 0..=sheet.nx {
            let top = sheet.index(i, sheet.ny);
            their_state.pin(top);
            my_state.pin(top);
        }
        let settings = Settings {
            substeps: 10,
            ramp: 0.5,
            ..Settings::default()
        };
        step(
            &mut their_state,
            &theirs.view(),
            &Fabric::TELA,
            &settings,
            &NoCollider,
        );
        step(
            &mut my_state,
            &mine.cloth(),
            &Fabric::TELA,
            &settings,
            &NoCollider,
        );
        assert!(my_state.is_finite());
        assert_ne!(
            my_state.pos[0],
            mine.state().pos[0],
            "{diagonals:?}: nothing moved"
        );
        assert_eq!(my_state.bytes(), their_state.bytes(), "{diagonals:?}");

        // The variants of the colours are another order of the same solve: the same
        // buffers but `tri_order`, and positions that differ by what the order is worth
        // in ten substeps of a strip that has just started to fall. Without the links:
        // pulled shut from 60 mm they throw the strip about, and any difference with it.
        let calm = ClothBuffers::build(&sheet.xy, &sheet.tris, &[]).expect("few colours");
        let mut their_state = State::new(&start, &calm.inv_area);
        for i in 0..=sheet.nx {
            their_state.pin(sheet.index(i, sheet.ny));
        }
        step(
            &mut their_state,
            &calm.view(),
            &Fabric::TELA,
            &settings,
            &NoCollider,
        );
        for (tri_order, tri_rounds) in [
            (ColorOrder::Descending, ROUNDS_NONE),
            (ColorOrder::Ascending, ROUNDS_COMPACT),
        ] {
            let variant = packed(&PackInput {
                tri_order,
                tri_rounds,
                ..input(&pieces, &start, &[])
            });
            assert!(variant.tri_colors.len() <= mine.tri_colors.len());
            assert_eq!(variant.hinges, mine.hinges);
            assert_eq!(variant.positions, mine.positions);
            let mut state = variant.state();
            for i in 0..=sheet.nx {
                state.pin(sheet.index(i, sheet.ny));
            }
            step(
                &mut state,
                &variant.cloth(),
                &Fabric::TELA,
                &settings,
                &NoCollider,
            );
            let apart = state
                .pos
                .iter()
                .zip(&their_state.pos)
                .map(|(a, b)| a.truncate().distance(b.truncate()))
                .fold(0.0, f32::max);
            let moved = their_state
                .pos
                .iter()
                .zip(&start)
                .map(|(a, b)| a.truncate().distance(*b))
                .fold(0.0, f32::max);
            println!(
                "{diagonals:?} {tri_order:?} {tri_rounds} rounds: {} colours, {apart} mm apart \
                 after ten substeps (moved {moved} mm)",
                variant.tri_colors.len() - 1
            );
            assert!(
                apart < VARIANT_TOL_MM,
                "{diagonals:?} {tri_order:?}: {apart} mm"
            );
        }
    }
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A waving closed line in four stretches, about `across` mm.
fn blob(across: f64) -> PatternPiece {
    let n = 800_u32;
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(n);
        let r = 0.5 * across * (1.0 + 0.1 * (5.0 * a).sin());
        p(r * a.cos() + across, -r * a.sin() + across)
    };
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * n / 4..(q + 1) * n / 4).map(point).collect())
        .collect();
    mesh_common::outline(&stretches)
}

/// A rectangle 300 × 200 mm; with `fold`, its left side on the fold.
fn rectangle(fold: bool, ws: &mut MeshWorkspace) -> SimMesh {
    let piece = mesh_common::outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
    ]);
    meshed(&piece, fold, ws)
}

fn meshed(piece: &PatternPiece, fold: bool, ws: &mut MeshWorkspace) -> SimMesh {
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| mesh::segments(e.len_mm, STEP_MM))
        .collect();
    let centre = [Some(CentreKind::Fold), None, None, None];
    let mut mesh = SimMesh::new();
    mesh_piece(
        &MeshInput {
            piece,
            counts: &counts,
            centre: if fold { &centre } else { &[] },
            grain: GRAIN_UP,
            step_mm: STEP_MM,
            diagonals: mesh::Diagonals::Alternate,
        },
        ws,
        &mut mesh,
    )
    .expect("a mesh");
    mesh
}

/// A garment of four meshes: a blob, its mirrored copy, a rectangle on the fold and a plain
/// one, sewn along a side and with a cord. Returns the meshes and the links.
fn garment_parts() -> (Vec<SimMesh>, Vec<Link>) {
    let mut ws = MeshWorkspace::new();
    let blob = meshed(&blob(400.0), false, &mut ws);
    let mut copy = SimMesh::new();
    blob.write_mirrored(&mut copy);
    let folded = rectangle(true, &mut ws);
    let plain = rectangle(false, &mut ws);
    assert!(folded.is_unfolded() && folded.rest.len() > plain.rest.len());
    let meshes = vec![blob, copy, folded, plain];
    let pieces: Vec<PackPiece<'_>> = meshes
        .iter()
        .map(|mesh| PackPiece { mesh, piece: 0 })
        .collect();
    let mut base = Vec::new();
    vertex_bases(&pieces, &mut base).expect("few vertices");
    // Stretch 0 of the blob with that of its copy, vertex for vertex; stretch 2 of the
    // plain rectangle with stretch 2 of the folded one; the bottom of the plain one a cord.
    let mut links = Vec::new();
    for (&a, &b) in meshes[0].edge(0).iter().zip(meshes[1].edge(0)) {
        links.push(Link {
            a: base[0] + a,
            b: base[1] + b,
            rest0: 30.0,
            rest1: 0.0,
        });
    }
    for (&a, &b) in meshes[3].edge(2).iter().zip(meshes[2].edge(2).iter().rev()) {
        links.push(Link {
            a: base[3] + a,
            b: base[2] + b,
            rest0: 30.0,
            rest1: 0.0,
        });
    }
    for pair in meshes[3].edge(1).windows(2) {
        links.push(Link {
            a: base[3] + pair[0],
            b: base[3] + pair[1],
            rest0: 10.0,
            rest1: 5.0,
        });
    }
    (meshes, links)
}

fn pieces_of(meshes: &[SimMesh]) -> Vec<PackPiece<'_>> {
    meshes
        .iter()
        .zip([4, 4, 9, 2])
        .map(|(mesh, piece)| PackPiece { mesh, piece })
        .collect()
}

#[test]
#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn a_garment_of_several_pieces_is_one_cloth() {
    let (meshes, links) = garment_parts();
    let pieces = pieces_of(&meshes);
    let start = flat(&pieces);
    let garment = packed(&input(&pieces, &start, &links));

    let n: usize = meshes.iter().map(|m| m.rest.len()).sum();
    let t: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    assert_eq!((garment.vertex_count(), garment.triangle_count()), (n, t));
    assert_eq!(garment.vertex_base.len(), 5);
    assert_eq!(garment.triangle_base.last(), Some(&(t as u32)));

    let mut area = 0.0;
    for (k, mesh) in meshes.iter().enumerate() {
        let (v0, t0) = (
            garment.vertex_base[k] as usize,
            garment.triangle_base[k] as usize,
        );
        assert_eq!(garment.vertex_base[k + 1] as usize - v0, mesh.rest.len());
        for (i, uv) in mesh.fabric.iter().enumerate() {
            let rest = garment.rest[v0 + i];
            assert_eq!(rest.uv, [uv.x as f32, uv.y as f32]);
            assert_eq!((rest.piece, rest.twin), (pieces[k].piece, 0));
        }
        for (j, tri) in mesh.triangles.iter().enumerate() {
            let packed = &garment.indices[3 * (t0 + j)..3 * (t0 + j + 1)];
            assert_eq!(packed, tri.map(|v| v + v0 as u32), "the winding is kept");
            let rest = garment.tri_rest[t0 + j];
            assert_eq!(rest.metric0, [1.0, 0.0, 1.0]);
            // inv · [e1 e2] is the identity.
            let [a, b, c] = tri.map(|v| mesh.fabric[v as usize]);
            let (e1, e2) = ((b - a).as_vec2(), (c - a).as_vec2());
            let [ia, ib, ic, id] = rest.inv;
            let product = [
                ia * e1.x + ib * e1.y,
                ia * e2.x + ib * e2.y,
                ic * e1.x + id * e1.y,
                ic * e2.x + id * e2.y,
            ];
            for (got, want) in product.iter().zip([1.0, 0.0, 0.0, 1.0]) {
                assert!((got - want).abs() < 1e-4, "{product:?}");
            }
        }
        area += mesh.area();
        // No hinge and no triangle joins two pieces.
        let own = |v: u32| (v0..v0 + mesh.rest.len()).contains(&(v as usize));
        for hinge in &garment.hinges {
            assert!(hinge.v.iter().all(|&v| own(v)) || !hinge.v.iter().any(|&v| own(v)));
        }
    }

    // The nodal areas are the area of the garment; no vertex is pinned.
    let nodal: f64 = garment
        .positions
        .iter()
        .map(|p| {
            assert!(p[3] > 0.0);
            1.0 / f64::from(p[3])
        })
        .sum();
    assert!(
        (nodal / area - 1.0).abs() < AREA_TOL,
        "{nodal} against {area}"
    );

    // One hinge per inner edge: 3·T = 2·inner + border.
    let border: usize = meshes
        .iter()
        .map(|m| {
            let mut sides: Vec<[u32; 2]> = m
                .triangles
                .iter()
                .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
                .map(|[a, b]| [a.min(b), a.max(b)])
                .collect();
            sides.sort_unstable();
            sides
                .chunk_by(|a, b| a == b)
                .filter(|run| run.len() == 1)
                .count()
        })
        .sum();
    assert_eq!(2 * garment.hinges.len() + border, 3 * t);
    for hinge in &garment.hinges {
        assert!(hinge.v[0] < hinge.v[1] && hinge.v[2] < hinge.v[3]);
        let sum: f32 = hinge.k.iter().sum();
        assert!(sum.abs() < 1e-6 && hinge.k.iter().all(|k| k.is_finite()));
    }

    // The links are those given, grouped: every one once, at its source; then the seam that
    // ends on the cord once more, in a colour of its own
    // (`a_pair_that_a_later_link_opens_is_solved_again_last`).
    assert_eq!(garment.links.len(), links.len() + 1);
    let mut seen = vec![false; links.len()];
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        assert_eq!(*link, links[source as usize]);
    }
    for &source in &garment.link_source[..links.len()] {
        assert!(!std::mem::replace(&mut seen[source as usize], true));
    }
    assert_eq!(garment.link_colors.len() - 1, 3, "a cord takes two colours");
    println!(
        "{n} vertices, {t} triangles: {} colours of triangles, {} of links",
        garment.tri_colors.len() - 1,
        garment.link_colors.len() - 1
    );
    assert!(garment.tri_colors.len() - 1 <= 12);

    // Flat with the right side up: every normal is +z, mirrored copy and folded half too.
    for normal in &garment.normals {
        assert_eq!(*normal, [0.0, 0.0, 1.0, 0.0]);
    }

    // Ten substeps of the reference solver on the garment: it falls, sewn, without NaN.
    let mut state = garment.state();
    let settings = Settings {
        substeps: 10,
        ..Settings::default()
    };
    step(
        &mut state,
        &garment.cloth(),
        &Fabric::TELA,
        &settings,
        &NoCollider,
    );
    assert!(state.is_finite());
    assert!(state.pos.iter().all(|p| p.y < 1000.0));
}

/// A seam pair that a link solved after it moves at one end is solved once more, in a colour of
/// its own after all the others: here the seam that ends on a cord, whose two ends the cords pull
/// apart along the border after the pair has closed them. Every link is in the colours before
/// it once, as without; the links of the last colour share no vertex; a garment where no pair
/// has a later link at an end has no such colour.
#[test]
fn a_pair_that_a_later_link_opens_is_solved_again_last() {
    let (meshes, links) = garment_parts();
    let pieces = pieces_of(&meshes);
    let start = flat(&pieces);
    let garment = packed(&input(&pieces, &start, &links));
    #[allow(clippy::float_cmp)] // a weld ends at exactly 0, a cord does not
    let cord = |l: &Link| l.rest1 != 0.0;
    let has = |l: &Link, v: u32| l.a == v || l.b == v;
    let last = garment.link_colors[garment.link_colors.len() - 2] as usize;
    assert_eq!(last, links.len(), "every link once before the last colour");
    let mut once = garment.link_source[..last].to_vec();
    once.sort_unstable();
    assert!(once.iter().copied().eq(0..links.len() as u32));

    let (sweep, again) = garment.links.split_at(last);
    for (&k, link) in garment.link_source[last..].iter().zip(again) {
        assert_eq!(*link, links[k as usize]);
    }
    let mut ends: Vec<u32> = again.iter().flat_map(|l| [l.a, l.b]).collect();
    ends.sort_unstable();
    assert!(ends.windows(2).all(|w| w[0] != w[1]), "one colour");
    for (at, link) in sweep.iter().enumerate() {
        let later = |v: u32| sweep[at + 1..].iter().any(|l| has(l, v));
        let opened = !cord(link) && (later(link.a) || later(link.b));
        if again.contains(link) {
            assert!(opened, "{link:?} is left closed by the sweep");
        } else if opened {
            let taken = again.iter().any(|l| has(l, link.a) || has(l, link.b));
            assert!(taken, "{link:?} is opened and not solved again");
        }
    }
    let on_cord = |v: u32| links.iter().any(|l| cord(l) && has(l, v));
    assert!(
        again.iter().any(|l| on_cord(l.a) || on_cord(l.b)),
        "the test garment has a seam that ends on its cord"
    );

    let pairs: Vec<Link> = links.iter().copied().filter(|l| !cord(l)).collect();
    let alone = |v: u32| pairs.iter().filter(|l| has(l, v)).count() == 1;
    assert!(pairs.iter().all(|l| alone(l.a) && alone(l.b)));
    let plain = packed(&input(&pieces, &start, &pairs));
    assert_eq!(
        plain.links.len(),
        pairs.len(),
        "no later link, no link twice"
    );
    assert_eq!(plain.link_colors.last(), Some(&(pairs.len() as u32)));
}

/// Wrapped round a cylinder of 200 mm along the warp, the normals point outwards.
#[test]
fn the_normals_point_to_the_right_side() {
    let (meshes, _) = garment_parts();
    let pieces = pieces_of(&meshes);
    let radius = 200.0_f64;
    let outward = |uv: &DVec2| {
        let a = uv.x / radius;
        DVec3::new(a.sin(), 0.0, a.cos())
    };
    let start: Vec<DVec3> = pieces
        .iter()
        .flat_map(|p| &p.mesh.fabric)
        .map(|uv| outward(uv) * radius + DVec3::new(0.0, uv.y, 0.0))
        .collect();
    let mut wrapped = input(&pieces, &[], &[]);
    wrapped.positions = Positions::F64(&start);
    let garment = packed(&wrapped);
    let mut worst = 1.0_f32;
    for (normal, uv) in garment
        .normals
        .iter()
        .zip(pieces.iter().flat_map(|p| &p.mesh.fabric))
    {
        let n = Vec3::new(normal[0], normal[1], normal[2]);
        assert!((n.length() - 1.0).abs() < 1e-5 && normal[3] == 0.0);
        worst = worst.min(n.dot(outward(uv).as_vec3()));
    }
    // Inside the mesh the error is of the order of (step / radius)²; on the border the
    // triangles are all on one side.
    assert!(worst > 0.999, "{worst}");

    // A vertex with no triangle, and one whose triangles cancel, get the fallback.
    let positions = [
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [5.0; 4],
    ];
    let mut normals = vec![[9.0; 4]];
    write_normals(
        &positions,
        &[0, 1, 2, 0, 2, 1],
        &[0, 2, 4, 6, 6],
        &[0, 3, 1, 5, 2, 4],
        &mut normals,
    );
    assert_eq!(normals, [NORMAL_FALLBACK; 4]);
    write_normals(
        &positions,
        &[0, 1, 2],
        &[0, 1, 2, 3, 3],
        &[0, 1, 2],
        &mut normals,
    );
    assert_eq!(normals[..3], [[0.0, 0.0, 1.0, 0.0]; 3]);
    assert_eq!(normals[3], NORMAL_FALLBACK);
}

/// The same bytes from buffers that have held another garment, in either precision of the
/// input; the descending order is the same partition backwards and nothing else changes.
#[test]
fn the_same_garment_twice_is_the_same_bytes() {
    let (meshes, links) = garment_parts();
    let pieces = pieces_of(&meshes);
    let start = flat(&pieces);
    let first = packed(&input(&pieces, &start, &links));

    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    // Something else first: fewer pieces in another order, no links.
    let other = [pieces[3], pieces[0]];
    pack(&input(&other, &flat(&other), &[]), &mut ws, &mut garment).expect("a garment");
    assert_ne!(garment, first);
    pack(&input(&pieces, &start, &links), &mut ws, &mut garment).expect("a garment");
    assert_eq!(garment.bytes().all(), first.bytes().all());
    assert_eq!(garment, first);

    // f64 in, the same f32 out; the identity as a metric is the paper.
    let start64: Vec<DVec3> = start.iter().map(|p| p.as_dvec3()).collect();
    let identity64 = vec![[1.0_f64, 0.0, 1.0]; first.triangle_count()];
    let identity32 = vec![[1.0_f32, 0.0, 1.0]; first.triangle_count()];
    for metric0 in [Metric::F64(&identity64), Metric::F32(&identity32)] {
        let double = PackInput {
            positions: Positions::F64(&start64),
            metric0,
            ..input(&pieces, &[], &links)
        };
        pack(&double, &mut ws, &mut garment).expect("a garment");
        assert_eq!(garment, first);
    }

    let arrays: Vec<[f32; 3]> = start.iter().map(Vec3::to_array).collect();
    let plain = PackInput {
        positions: Positions::Xyz(&arrays),
        ..input(&pieces, &[], &links)
    };
    pack(&plain, &mut ws, &mut garment).expect("a garment");
    assert_eq!(garment, first);

    // A metric of its own lands in its triangle, rounded.
    let metric: Vec<[f64; 3]> = (0..first.triangle_count())
        .map(|t| [0.5 + t as f64 * 1e-5, 0.1, 0.25])
        .collect();
    let grown = PackInput {
        metric0: Metric::F64(&metric),
        ..input(&pieces, &start, &links)
    };
    pack(&grown, &mut ws, &mut garment).expect("a garment");
    for (rest, m) in garment.tri_rest.iter().zip(&metric) {
        assert_eq!(rest.metric0, m.map(|x| x as f32));
    }

    // Rounds of iterated greedy: other colours of the triangles, no more of them, and
    // everything else to the byte.
    let compact = PackInput {
        tri_rounds: ROUNDS_COMPACT,
        ..input(&pieces, &start, &links)
    };
    pack(&compact, &mut ws, &mut garment).expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    assert!(garment.tri_colors.len() <= first.tri_colors.len());
    assert_ne!(garment.tri_order, first.tri_order);
    garment.tri_order.clone_from(&first.tri_order);
    garment.tri_colors.clone_from(&first.tri_colors);
    assert_eq!(garment, first);

    // Descending: the groups of the triangles backwards, everything else to the byte.
    let descending = PackInput {
        tri_order: ColorOrder::Descending,
        tri_rounds: ROUNDS_NONE,
        ..input(&pieces, &start, &links)
    };
    pack(&descending, &mut ws, &mut garment).expect("a garment");
    garment
        .cloth()
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    let (mut order, mut offsets) = (Vec::new(), Vec::new());
    reverse_groups(
        &first.tri_order,
        &first.tri_colors,
        &mut order,
        &mut offsets,
    );
    assert_eq!(
        (&garment.tri_order, &garment.tri_colors),
        (&order, &offsets)
    );
    assert_ne!(garment.tri_order, first.tri_order);
    garment.tri_order.clone_from(&first.tri_order);
    garment.tri_colors.clone_from(&first.tri_colors);
    assert_eq!(garment, first);
}

#[test]
fn what_cannot_be_packed_is_refused_and_leaves_nothing() {
    let sheet = Sheet::new(2, 2, 10.0, Diagonals::Same);
    let mesh = mesh_of(&sheet);
    let pieces = [PackPiece {
        mesh: &mesh,
        piece: 0,
    }; 2];
    let start = flat(&pieces);
    let link = |a, b| {
        [Link {
            a,
            b,
            rest0: 1.0,
            rest1: 0.0,
        }]
    };
    let mut broken = mesh.clone();
    broken.triangles[3][1] = 9;
    let broken_pieces = [
        pieces[0],
        PackPiece {
            mesh: &broken,
            piece: 0,
        },
    ];
    let metric = [[1.0_f32, 0.0, 1.0]; 15];

    let (out_of_range, to_itself) = (link(0, 18), link(17, 17));
    let short = PackInput {
        metric0: Metric::F32(&metric),
        ..input(&pieces, &start, &[])
    };
    let cases = [
        (
            input(&pieces, &start[1..], &[]),
            PackError::Length("positions"),
        ),
        (short, PackError::Length("metric0")),
        (
            input(&pieces, &start, &out_of_range),
            PackError::Index("links"),
        ),
        (
            input(&pieces, &start, &to_itself),
            PackError::Links(ColorError::Repeated { constraint: 0 }),
        ),
        (
            input(&broken_pieces, &start, &[]),
            PackError::Index("triangles"),
        ),
    ];
    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    for (case, why) in cases {
        pack(&input(&pieces, &start, &[]), &mut ws, &mut garment).expect("a garment");
        assert_eq!(garment.vertex_count(), 18);
        assert_eq!(pack(&case, &mut ws, &mut garment), Err(why));
        assert_eq!(garment, Garment::new(), "{why}");
    }

    // No piece at all is an empty garment the solver takes.
    let nothing = packed(&input(&[], &[], &[]));
    assert_eq!(nothing.vertex_count(), 0);
    assert_eq!(
        (&nothing.tri_colors[..], &nothing.link_colors[..]),
        (&[0][..], &[0][..])
    );
    assert_eq!(nothing.vert_tri_offsets, [0]);
}

/// A sheet with its inner points moved, links between random vertices.
fn sheets() -> impl Strategy<Value = (Sheet, Vec<Link>, usize)> {
    (1..9_usize, 1..9_usize, any::<bool>(), 1..4_usize).prop_flat_map(|(nx, ny, same, copies)| {
        let n = ((nx + 1) * (ny + 1) * copies) as u32;
        let moves = proptest::collection::vec((-0.3..0.3_f64, -0.3..0.3_f64), 7);
        let links = proptest::collection::vec((0..n, 1..n, 0.0..40.0_f32, 0.0..40.0_f32), 0..30);
        (moves, links).prop_map(move |(moves, links)| {
            let diagonals = if same {
                Diagonals::Same
            } else {
                Diagonals::Alternate
            };
            let mut sheet = Sheet::new(nx, ny, 10.0, diagonals);
            for v in 0..sheet.vertex_count() {
                if !sheet.on_rim(v) {
                    let (dx, dy) = moves[v % moves.len()];
                    sheet.xy[v] += DVec2::new(dx, dy) * 10.0;
                }
            }
            // `b` is never `a`: a shift of 1..n round the vertices.
            let links = links
                .into_iter()
                .map(|(a, shift, rest0, rest1)| Link {
                    a,
                    b: (a + shift) % n,
                    rest0,
                    rest1,
                })
                .collect();
            (sheet, links, copies)
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Whatever the sheets and the links: a cloth the solver takes (indices, colours with
    /// no vertex twice, vertex tables), the same bytes from buffers that held another one,
    /// and a copy of a piece packed after it is the piece shifted.
    #[test]
    fn any_garment_is_a_cloth(
        (sheet, links, copies) in sheets(),
        (dirt, dirt_links, dirt_copies) in sheets(),
    ) {
        let mesh = mesh_of(&sheet);
        let pieces = vec![PackPiece { mesh: &mesh, piece: 3 }; copies];
        let start = flat(&pieces);
        let garment = packed(&input(&pieces, &start, &links));
        let per = sheet.vertex_count();
        prop_assert_eq!(garment.vertex_count(), per * copies);
        prop_assert!(garment.tri_colors.len() - 1 <= 12);

        let dirt_mesh = mesh_of(&dirt);
        let dirt_pieces = vec![PackPiece { mesh: &dirt_mesh, piece: 1 }; dirt_copies];
        let mut ws = PackWorkspace::new();
        let mut again = Garment::new();
        pack(&input(&dirt_pieces, &flat(&dirt_pieces), &dirt_links), &mut ws, &mut again)
            .expect("a garment");
        pack(&input(&pieces, &start, &links), &mut ws, &mut again).expect("a garment");
        prop_assert_eq!(again.bytes().all(), garment.bytes().all());

        // The copies are the first piece, shifted.
        let single = packed(&input(&pieces[..1], &start[..per], &[]));
        let (t, h) = (single.triangle_count(), single.hinges.len());
        prop_assert_eq!(garment.hinges.len(), h * copies);
        for k in 0..copies {
            let shift = (k * per) as u32;
            prop_assert_eq!(&garment.tri_rest[k * t..(k + 1) * t], &single.tri_rest[..]);
            prop_assert_eq!(&garment.positions[k * per..(k + 1) * per], &single.positions[..]);
            for (hinge, one) in garment.hinges[k * h..(k + 1) * h].iter().zip(&single.hinges) {
                prop_assert_eq!(hinge.v, one.v.map(|v| v + shift));
                prop_assert_eq!(hinge.k, one.k);
            }
        }
        // One piece is what the stand-ins of T05 make.
        let theirs = ClothBuffers::build(&sheet.xy, &sheet.tris, &[]).expect("few colours");
        prop_assert_eq!(&single.hinges, &theirs.hinges);
        prop_assert_eq!(&single.tri_rest, &theirs.tri_rest);
        prop_assert_eq!(&single.tri_order, &theirs.tri_order);
        prop_assert_eq!(&single.vert_hinge_entries, &theirs.vert_hinge_entries);
        let w: Vec<f32> = single.positions.iter().map(|p| p[3]).collect();
        prop_assert_eq!(&w, &theirs.inv_area);
    }

    /// Whatever the sheets and the links (half of them welds, the others cords): the lists
    /// of the contact are sorted, symmetric, hold the class and its ring, and are those of
    /// the oracle; the buffers of today keep their bytes; the same bytes from buffers that
    /// held another garment.
    #[test]
    fn the_lists_of_the_contact_of_any_garment(
        (sheet, links, copies) in sheets(),
        (dirt, dirt_links, dirt_copies) in sheets(),
    ) {
        // A final rest of exactly 0 is a weld: every other link.
        let links: Vec<Link> = links
            .iter()
            .enumerate()
            .map(|(k, l)| Link { rest1: if k % 2 == 0 { 0.0 } else { l.rest1 + 1.0 }, ..*l })
            .collect();
        let mesh = mesh_of(&sheet);
        let pieces = vec![PackPiece { mesh: &mesh, piece: 3 }; copies];
        let start = flat(&pieces);
        let plain = packed(&input(&pieces, &start, &links));
        let mut garment = plain.clone();
        let mut ws = PackWorkspace::new();
        pack_touch(&mut ws, &mut garment).expect("the lists");
        prop_assert_eq!(garment.bytes().all(), plain.bytes().all());
        if let Err(wrong) = check_touch(&garment) {
            prop_assert!(false, "{}", wrong);
        }
        let mut weld = Vec::new();
        weld_classes(garment.vertex_count(), &garment.links, &mut weld);
        let (mut offsets, mut entries) = (Vec::new(), Vec::new());
        skip_rows(&garment.cloth(), &weld, SKIP_RINGS, &mut offsets, &mut entries);
        prop_assert_eq!(&garment.touch_skip_offsets, &offsets);
        prop_assert_eq!(&garment.touch_skip_entries, &entries);

        let dirt_mesh = mesh_of(&dirt);
        let dirt_pieces = vec![PackPiece { mesh: &dirt_mesh, piece: 1 }; dirt_copies];
        let mut again = Garment::new();
        pack(&input(&dirt_pieces, &flat(&dirt_pieces), &dirt_links), &mut ws, &mut again)
            .expect("a garment");
        pack_touch(&mut ws, &mut again).expect("the lists");
        pack(&input(&pieces, &start, &links), &mut ws, &mut again).expect("a garment");
        pack_touch(&mut ws, &mut again).expect("the lists");
        prop_assert_eq!(again.touch_bytes().all(), garment.touch_bytes().all());
    }
}
