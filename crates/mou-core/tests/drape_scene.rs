//! The garment on the body as the scene builds it (M4-T03): the reference garments worn are
//! the chain of the simulation run by hand on the same table (`common/sim_garment.rs`), byte
//! for byte; the build goes in slices of at most `DRAPE_SLICE_MS`; a piece is meshed again
//! only when what it is meshed from changes. The numbers are printed (`--nocapture`).

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::sync::OnceLock;
use std::time::Instant;

use glam::Vec4;
use mou_core::scene::drape::{DRAPE_TRI_ORDER, DRAPE_TRI_ROUNDS};
use mou_core::scene::trim::stiffness;
use mou_core::scene::{DRAPE_SLICE_MS, DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Command, Engine, Mode};
use mou_sim::mesh::{MeshWorkspace, SimMesh};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack_stiffened, pack_taped,
    pack_touch,
};
use mou_sim::place::{PlaceWorkspace, Placed, place_piece_on};
use mou_sim::sew::{LoopClass, Loops, Sewing, loops, sew};
use sim_garment::{OnBody, Pieces, garment, skin_field};

const GARMENTS: [(&str, &str); 7] = [
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
    (
        "gonna-piega",
        include_str!("../../../tests/golden/gonna-piega/project.json"),
    ),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    (
        "gonna-ruota",
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
    ),
    (
        "corpetto-manica",
        include_str!("../../../tests/golden/corpetto-manica/project.json"),
    ),
    (
        "abito",
        include_str!("../../../tests/golden/abito/project.json"),
    ),
];

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The chain of the simulation by hand, as `sim_place_golden.rs` and `sim_loops_golden.rs`
/// run it, for a garment that is worn: what the scene must give ([`ByHand`]).
fn by_hand(engine: &Engine) -> ByHand {
    let pattern = &engine.scene().pattern;
    let pieces = Pieces::of(engine);
    let meshes = pieces.meshes(engine, &mut MeshWorkspace::new());
    let on_body = OnBody::of(engine, &pieces);
    let mut sewing = Sewing::new();
    sew(
        &pieces.sewn(engine),
        &meshes,
        &pattern.seams().seams,
        &mut sewing,
    );
    let mut found = Loops::new();
    loops(&pieces.sewn(engine), &meshes, &sewing, &mut found);
    let mut all: Vec<(SimMesh, Placed, u32)> = Vec::new();
    let mut ws = PlaceWorkspace::new();
    // The field of the skin, in one go: the one the scene builds in slices (M4-T17), with the
    // points of the breasts blunt (D203).
    let field = skin_field(engine);
    for (i, mesh) in meshes.iter().enumerate() {
        let mut placed = Placed::new();
        place_piece_on(
            &on_body.input(engine, &pieces, &meshes, i),
            &field,
            &mut ws,
            &mut placed,
        )
        .expect("a pose");
        let id = pieces.ids[i].0;
        if pieces.copies[i] {
            let (mut copy, mut copy_placed) = (SimMesh::new(), Placed::new());
            mesh.write_mirrored(&mut copy);
            placed.write_mirrored(&mut copy_placed);
            all.push((mesh.clone(), placed, id));
            all.push((copy, copy_placed, id));
        } else {
            all.push((mesh.clone(), placed, id));
        }
    }
    let positions: Vec<[f32; 3]> = all.iter().flat_map(|a| a.1.positions.clone()).collect();
    let metric0: Vec<[f32; 3]> = all.iter().flat_map(|a| a.1.metric0.clone()).collect();
    let start: Vec<Vec4> = positions
        .iter()
        .map(|&[x, y, z]| Vec4::new(x, y, z, 0.0))
        .collect();
    sewing.set_start(&start);
    found.classify(&positions);
    let list: Vec<PackPiece> = all
        .iter()
        .map(|a| PackPiece {
            mesh: &a.0,
            piece: a.2,
        })
        .collect();
    let input = PackInput {
        pieces: &list,
        positions: Positions::Xyz(&positions),
        metric0: Metric::F32(&metric0),
        links: &sewing.links,
        tri_order: DRAPE_TRI_ORDER,
        tri_rounds: DRAPE_TRI_ROUNDS,
    };
    // As stiff as its layers (D175). The lines on the garment are those the scene found
    // (`trim_golden` and `worn_zip` hold them): the factors and the pack are run here.
    let drape = &engine.scene().drape;
    #[allow(clippy::cast_possible_truncation)] // a step of the lattice, mm
    let step = drape.step_mm() as f32;
    let zips = &drape.zips().vertices;
    let times: Vec<f32> = drape
        .trim()
        .iter()
        .enumerate()
        .map(|(v, trim)| {
            // Beside the length of a zip, not where its seam goes on sewn.
            let zip = zips
                .get(v)
                .filter(|z| z[1] >= 0.0 && z[2] >= 0.0)
                .map_or(0.0, |z| z[0]);
            stiffness(trim, zip, step)
        })
        .collect();
    let (mut garment, mut untaped, mut before) = (Garment::new(), Garment::new(), Garment::new());
    let ws = &mut PackWorkspace::new();
    pack_stiffened(&input, &found, &times, ws, &mut garment).expect("a garment");
    pack_touch(ws, &mut garment).expect("the lists of the contact");
    pack_stiffened(&input, &Loops::new(), &times, ws, &mut untaped).expect("a garment");
    pack_taped(&input, &found, ws, &mut before).expect("a garment");
    ByHand {
        garment,
        loops: found,
        untaped,
        before,
        times,
    }
}

/// What [`by_hand`] gives.
struct ByHand {
    /// What the scene must give.
    garment: Garment,
    /// The loops of its free border.
    loops: Loops,
    /// The same garment packed without its loops.
    untaped: Garment,
    /// The garment of before D175: no hinge across a seam, every hinge as its cloth.
    before: Garment,
    /// Per vertex, how many times as stiff as its cloth.
    times: Vec<f32>,
}

/// Whether `worn` is `before` but for how it bends (D175): every buffer the same bytes
/// except the hinges and their lists by vertex; the hinges of before the first of `worn`,
/// on the same vertices, with the same weights to the bit where both ends of the edge are
/// one layer of cloth.
fn stiffer_only(worn: &Garment, before: &Garment, times: &[f32]) -> bool {
    let (a, b) = (worn.bytes(), before.bytes());
    let others = |g: mou_sim::pack::GarmentBytes<'_>| {
        [
            g.positions,
            g.normals,
            g.rest,
            g.indices,
            g.tri_rest,
            g.tri_order,
            g.vert_tri_offsets,
            g.vert_tri_entries,
            g.links,
            g.bands,
            g.band_vertices,
        ]
        .map(<[u8]>::to_vec)
    };
    let plain = |v: u32| times[v as usize].to_bits() == 1.0_f32.to_bits();
    others(a) == others(b)
        && worn.tri_colors == before.tri_colors
        && worn.link_colors == before.link_colors
        && worn.link_source == before.link_source
        && worn.vertex_base == before.vertex_base
        && worn.triangle_base == before.triangle_base
        && worn.hinges.len() >= before.hinges.len()
        && worn.hinges.iter().zip(&before.hinges).all(|(h, old)| {
            h.v == old.v
                && (!(plain(h.v[0]) && plain(h.v[1]))
                    || h.k.map(f32::to_bits) == old.k.map(f32::to_bits))
        })
}

fn wear(engine: &mut Engine) {
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
}

fn same_bytes(a: &Garment, b: &Garment) -> bool {
    a.bytes().all() == b.bytes().all()
        && a.tri_colors == b.tri_colors
        && a.link_colors == b.link_colors
        && a.link_source == b.link_source
        && a.vertex_base == b.vertex_base
        && a.triangle_base == b.triangle_base
}

#[test]
fn every_reference_garment_worn_is_the_chain_of_the_simulation() {
    for (name, json) in GARMENTS {
        for size in [38, 44, 54] {
            let mut engine = garment(json, size);
            // The kinds of the centres the scene reads are those the table shows.
            let pieces = Pieces::of(&engine);
            for (i, id) in pieces.ids.iter().enumerate() {
                let kinds = engine
                    .scene()
                    .pattern
                    .centre_kinds(*id)
                    .expect("a piece of the table");
                let shown = &pieces.centres[i];
                let none = shown.iter().all(Option::is_none);
                assert!(
                    kinds == &shown[..] || (kinds.is_empty() && none),
                    "{name} {size} {id:?}: {kinds:?} against {shown:?}"
                );
            }
            wear(&mut engine);
            assert_eq!(
                engine.write_update_json().map(|_| ()),
                Some(()),
                "an update"
            );
            let drape = &engine.scene().drape;
            assert_eq!(drape.status(), DrapeStatus::Ready, "{name} {size}");
            let worn = drape.garment().expect("a garment");
            let ByHand {
                garment: expected,
                loops: found,
                untaped,
                before,
                times,
            } = by_hand(&engine);
            assert!(
                same_bytes(worn, &expected),
                "{name} {size}: the garment is not the chain by hand"
            );
            // But for how it bends, the garment of before (D175).
            assert!(
                stiffer_only(worn, &before, &times),
                "{name} {size}: more than the hinges changed"
            );
            // Some of it is more than one layer, and not all of it (a factor is 1 or more).
            let plain = times.iter().filter(|t| **t <= 1.0).count();
            assert!(
                (1..times.len()).contains(&plain),
                "{name} {size}: {plain} vertices of {} are one layer",
                times.len()
            );
            // The lists of the contact of cloth on cloth (AC-T07).
            assert!(
                worn.touches() && worn.touch_bytes().all() == expected.touch_bytes().all(),
                "{name} {size}: the lists of the contact"
            );
            // The loops of its free border (M4-T06b): those of the chain by hand, and the
            // tapes packed are the ones that have a class.
            assert!(drape.loops() == &found, "{name} {size}: the loops");
            assert_eq!(worn.bands.len(), found.taped(), "{name} {size}: tapes");
            let count = |class: LoopClass| found.class.iter().filter(|c| **c == class).count();
            let said = format!(
                "{} high, {} cords, {} bare, {} chains left open",
                count(LoopClass::High),
                count(LoopClass::Cord),
                count(LoopClass::Bare),
                found.open_chains
            );
            // One high loop on every mirrored garment (a waist or a neckline), and the two
            // cords of the sleeves; `gonna` and `corpetto`, cut twice with no centre, are
            // two halves whose border is a bare loop each (D89): no tape, and so the bytes
            // of the garment packed without loops.
            let halves = name == "gonna" || name == "corpetto";
            let cords = if name == "corpetto-manica" { 2 } else { 0 };
            assert_eq!(
                (
                    count(LoopClass::High),
                    count(LoopClass::Cord),
                    found.open_chains
                ),
                (usize::from(!halves), cords, 0),
                "{name} {size}: {said}"
            );
            if halves {
                assert!(
                    worn.bands.is_empty() && worn.band_vertices.is_empty(),
                    "{name} {size}: a tape on half a garment"
                );
                assert!(
                    same_bytes(worn, &untaped),
                    "{name} {size}: not the bytes of the garment with no tape"
                );
            }
            assert!(
                worn.positions.iter().flatten().all(|x| x.is_finite()),
                "{name} {size}: not a number"
            );
            println!(
                "{name} {size}: {} vertices, {} triangles, {} links, {} colours; {said}",
                worn.vertex_count(),
                worn.triangle_count(),
                worn.links.len(),
                worn.tri_colors.len().saturating_sub(1),
            );
        }
    }
}

static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

/// The build of the dress by updates with a clock: how many, the longest, the whole.
fn slices(engine: &Engine, scene: &mut DrapeScene) -> (usize, f64, f64) {
    let input = DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: Some(now_ms),
        hold: false,
    };
    let (mut count, mut worst, mut total) = (0, 0.0_f64, 0.0);
    loop {
        let t = Instant::now();
        scene.update(&input);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        count += 1;
        worst = worst.max(ms);
        total += ms;
        if !scene.pending() {
            break;
        }
    }
    (count, worst, total)
}

#[test]
fn the_dress_is_built_in_slices_and_meshed_once() {
    let mut engine = garment(ABITO, 44);
    // The table settled; the garment wanted and built outside the engine, with a clock.
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    assert!(engine.scene().pattern.settled());
    let mut scene = DrapeScene::new();
    let (count, mut worst, total) = slices(&engine, &mut scene);
    assert_eq!(scene.status(), DrapeStatus::Ready);
    let (builds, meshes) = scene.builds();
    let pieces = scene.pieces().count() as u64;
    assert_eq!((builds, meshes), (1, pieces));
    // The other tests, and other programs, run beside this one and take the cores: the best of some
    // new scenes says what a build costs. The cap is the plan's, with no slack.
    for _ in 0..12 {
        if worst <= DRAPE_SLICE_MS {
            break;
        }
        worst = worst.min(slices(&engine, &mut DrapeScene::new()).1);
    }
    println!(
        "abito 44: {} vertices in {count} slices, worst {worst:.2} ms, total {total:.1} ms; \
         {meshes} pieces meshed",
        scene.garment().map_or(0, Garment::vertex_count)
    );
    assert!(
        worst <= DRAPE_SLICE_MS,
        "a slice of {worst:.2} ms (cap {DRAPE_SLICE_MS})"
    );
    let first = scene.garment().cloned().expect("a garment");
    let revision = scene.revision();

    // Nothing changed: nothing done.
    let (count, _, _) = slices(&engine, &mut scene);
    assert_eq!(count, 1);
    assert_eq!(scene.builds(), (1, pieces));
    assert_eq!(scene.revision(), revision);

    // The pose asked for again: posed and packed again, not meshed, a new revision.
    scene.request_pose();
    slices(&engine, &mut scene);
    assert_eq!(scene.builds(), (2, pieces));
    assert_eq!(scene.revision(), revision + 1);
    assert!(same_bytes(scene.garment().expect("a garment"), &first));

    // Off: no garment; on again with the same table, the same bytes.
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: false,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Off);
    assert!(scene.garment().is_none());
}

#[test]
fn a_new_size_meshes_the_dress_again_and_gives_the_garment_of_a_new_engine() {
    let mut engine = garment(ABITO, 44);
    wear(&mut engine);
    let (_, meshes) = engine.scene().drape.builds();
    let revision = engine.scene().drape.revision();
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: mou_core::GestureId(9100),
    });
    engine.settle();
    let drape = &engine.scene().drape;
    assert_eq!(drape.status(), DrapeStatus::Ready);
    assert!(drape.revision() > revision);
    assert!(drape.builds().1 > meshes, "the pieces are meshed again");

    let mut fresh = garment(ABITO, 54);
    wear(&mut fresh);
    let (a, b) = (
        engine.scene().drape.garment().expect("a garment"),
        fresh.scene().drape.garment().expect("a garment"),
    );
    assert!(same_bytes(a, b), "the garment of a new engine");

    // Back to the table and out: the garment stays, the state is still.
    for mode in [Mode::Body, Mode::Pieces, Mode::Pattern] {
        engine.submit(Command::SetMode { mode });
        engine.settle();
        assert_eq!(
            engine.scene().drape.status(),
            DrapeStatus::Ready,
            "{mode:?}"
        );
    }
}
