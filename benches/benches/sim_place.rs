//! `sim/place_abito` (M4-T04, budget 20 ms): the initial pose of the dress of
//! `tests/golden/abito` at size 44 (`mou_sim::place::place_piece_on`, with the field of the
//! skin of its body): its four pieces, each from its simulation mesh, its two outlines, its
//! flattening and the working surface to where every vertex starts on the body and the
//! metric every triangle starts with, and the mirrored copy of the two pieces that are cut
//! twice; with a workspace and poses that have already grown. The two pieces of the bodice
//! are what they were on the body; the two of the skirt are opened to half a circle and
//! lengthened: their 500 mm of hem are hung from the body outside the skin (M4-T20a, D80),
//! and the fan is carried back by two harmonic maps each. Each pose is then taken out of
//! itself (`part_piece`, D170): on the dress nothing crosses, so it is the cost of the count,
//! about a millisecond of the five. What the garment scene runs when the final outline of a
//! piece or the body changed (D60, D61, D80), two units of work a piece of
//! `scene/drape_build_abito` once the scene passes its field.

#[allow(dead_code)]
#[path = "../../crates/mou-core/tests/common/sim_garment.rs"]
mod sim_garment;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use mou_sim::mesh::MeshWorkspace;
use mou_sim::place::{Parted, PlaceWorkspace, Placed, part_piece, place_piece_on};
use mou_sim::sdf::SdfGrid;
use sim_garment::{OnBody, Pieces, garment};

const ABITO: &str = include_str!("../../tests/golden/abito/project.json");

fn place_abito(c: &mut Criterion) {
    let engine = garment(ABITO, 44);
    let pieces = Pieces::of(&engine);
    let meshes = pieces.meshes(&engine, &mut MeshWorkspace::new());
    let on_body = OnBody::of(&engine, &pieces);
    let inputs: Vec<_> = (0..pieces.ids.len())
        .map(|i| on_body.input(&engine, &pieces, &meshes, i))
        .collect();

    let body = &engine.scene().body;
    let field = SdfGrid::build(body.skin_positions(), body.topology().triangles());

    let mut ws = PlaceWorkspace::new();
    let mut placed: Vec<Placed> = inputs.iter().map(|_| Placed::new()).collect();
    let mut copies: Vec<Placed> = inputs.iter().map(|_| Placed::new()).collect();
    // Guard: the dress of the name, its skirt carried back onto the body.
    let mut vertices = 0;
    let (mut opened, mut hems) = (0, 0);
    for (i, input) in inputs.iter().enumerate() {
        let stats = place_piece_on(input, &field, &mut ws, &mut placed[i]).expect("a pose");
        assert_eq!(
            (stats.flipped, stats.blocked),
            (0, 0),
            "sim/place_abito: piece {i}"
        );
        assert_eq!(
            part_piece(input, Some(&field), &mut ws, &mut placed[i]),
            Parted {
                clear: true,
                ..Parted::default()
            },
            "sim/place_abito: piece {i} does not start across itself"
        );
        opened += usize::from(!stats.identity);
        hems += stats.hems;
        vertices += placed[i].positions.len() * if pieces.copies[i] { 2 } else { 1 };
    }
    assert_eq!(
        (inputs.len(), opened, hems),
        (4, 2, 2),
        "sim/place_abito: the pieces, and the hems hung"
    );
    // About 5,400 at the 15 mm of D77 (11,900 at 10 mm).
    assert!(
        (5_000..6_000).contains(&vertices),
        "sim/place_abito: {vertices} vertices"
    );

    let mut group = c.benchmark_group("sim");
    group.bench_function("place_abito", |b| {
        b.iter(|| {
            let mut steps = 0;
            for (i, input) in inputs.iter().enumerate() {
                let stats = place_piece_on(black_box(input), &field, &mut ws, &mut placed[i]);
                steps += stats.map_or(0, |s| s.steps + s.plane_steps);
                steps += part_piece(input, Some(&field), &mut ws, &mut placed[i]).before;
                if pieces.copies[i] {
                    placed[i].write_mirrored(&mut copies[i]);
                }
            }
            black_box(steps)
        });
    });
    group.finish();
}

criterion_group!(benches, place_abito);
criterion_main!(benches);
