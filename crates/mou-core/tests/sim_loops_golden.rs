//! The loops of free border (M4-T06b, D83) of the five mirrored reference garments of
//! `tests/golden/` at the sizes 38, 44 and 54: `mou_sim::sew::loops` on the garment sewn,
//! the classes read from the pose of M4-T04 (`Loops::classify`), the tapes and the weight in
//! the packed garment (`mou_sim::pack::pack_taped`).
//!
//! What is checked, and printed (`--nocapture`: the table of the cosines):
//!
//! - the invariants of `loops_common::check_loops`: every free segment of the garment on one
//!   loop, the jumps between vertices sewn together, the lengths those of the paper;
//! - no chain left open: the five garments are whole;
//! - **the guard of D83**: every loop is in the class written before measuring (waist of
//!   the skirts and neckline of the bodices and of the dress high; armholes and hems bare;
//!   bottom of the sleeves a cord), and no cosine is within 0.1 of the threshold. The loops
//!   are named from where they are in the pose, never from their cosine;
//! - no step of a loop with a tape starts with no length in the pose;
//! - packed, the garment is a cloth the reference solver takes, its tapes are the loops
//!   that have one, and `pos.w` is to the bit what `cpu::band_areas` and
//!   `cpu::inv_area_with` give on the garment packed without tapes;
//! - the same bytes from buffers that held another garment.
//!
//! The two reference garments without a centre, `gonna` and `corpetto`, are apart
//! ([`the_garments_without_a_centre_have_no_tape`], D89): cut twice and joined nowhere,
//! each is two halves, and the free border of a half is one bare loop of its own.

#[allow(dead_code)]
#[path = "../../mou-sim/tests/loops_common/mod.rs"]
mod loops_common;
#[allow(dead_code)]
#[path = "../../mou-sim/tests/mesh_common/mod.rs"]
mod mesh_common;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::fmt::Write as _;

use loops_common::check_loops;
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{BAND_CLOTH_MM, BAND_JUMP, band_areas, inv_area_with};
use mou_sim::mesh::{MeshWorkspace, SimMesh};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_taped,
};
use mou_sim::place::{PlaceWorkspace, Placed, place_piece};
use mou_sim::sew::{HIGH_COSINE, LoopClass, Loops, Sewing, loops, sew};
use sim_garment::{OnBody, Pieces, garment};

const SIZES: [u32; 3] = [38, 44, 54];

const GARMENTS: [(&str, &str); 5] = [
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

/// The guard of D83: no cosine this near the threshold [`HIGH_COSINE`].
const GUARD: f64 = 0.1;

/// A loop whose centre is this far from the middle plane of the body, mm, is on one side
/// of it: an armhole, the bottom of a sleeve. A waist, a neckline and a hem go round the
/// middle and have their centre within millimetres of it.
const OFF_CENTRE_MM: f64 = 60.0;

/// The shortest step of a loop with a tape in the pose, mm: a side of no length stops the
/// solve of its tape until the cloth opens it again (the limit of `cpu::bands`, M4-T13a).
/// Measured: 9.4 mm (the gathered bottom of the sleeve of `corpetto-manica` at 54, which
/// starts where it was cut from, shorter than it is on the paper), 13.9 mm on the high loops.
const STEP_MIN_MM: f32 = 1.0;

/// What a loop of a reference garment is, told from where it is in the pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rim {
    Waist,
    Neckline,
    Armhole,
    Hem,
    SleeveBottom,
}

impl Rim {
    /// The class D83 wrote for it before anything was measured.
    fn expected(self) -> LoopClass {
        match self {
            Self::Waist | Self::Neckline => LoopClass::High,
            Self::Armhole | Self::Hem => LoopClass::Bare,
            Self::SleeveBottom => LoopClass::Cord,
        }
    }
}

/// One row of the table.
struct Row {
    rim: Rim,
    entries: usize,
    jumps: usize,
    paper_mm: f32,
    tape_mm: f32,
    /// The centre of the loop in the pose, mm.
    centre: [f64; 3],
    /// Its shortest step that is not a jump, in the pose, mm.
    shortest_mm: f32,
    cosine: f64,
    class: LoopClass,
}

/// The garment sewn, posed and looped.
struct Looped {
    worn: Vec<SimMesh>,
    start: Vec<[f32; 3]>,
    metric: Vec<[f32; 3]>,
    sewing: Sewing,
    loops: Loops,
}

fn looped(name: &str, size: u32, json: &str, ws: &mut (MeshWorkspace, PlaceWorkspace)) -> Looped {
    let engine = garment(json, size);
    let pattern = &engine.scene().pattern;
    let pieces = Pieces::of(&engine);
    let meshes = pieces.meshes(&engine, &mut ws.0);
    let on_body = OnBody::of(&engine, &pieces);
    let sew_pieces = pieces.sewn(&engine);
    let seams = &pattern.seams().seams;
    let mut sewing = Sewing::new();
    sew(&sew_pieces, &meshes, seams, &mut sewing);
    assert!(
        sewing.unsewn.is_empty() && sewing.unpaired == 0,
        "{name} {size}: not sewn"
    );

    // The pose: each piece, then its mirrored copy (the numbering of `sew`).
    let (mut worn, mut start, mut metric) = (Vec::new(), Vec::new(), Vec::new());
    let (mut placed, mut copy) = (Placed::new(), Placed::new());
    for (i, mesh) in meshes.iter().enumerate() {
        let input = on_body.input(&engine, &pieces, &meshes, i);
        place_piece(&input, &mut ws.1, &mut placed)
            .unwrap_or_else(|e| panic!("{name} {size} {:?}: {e}", pieces.ids[i]));
        assert_eq!(sewing.piece_first[i] as usize, start.len(), "the numbering");
        start.extend_from_slice(&placed.positions);
        metric.extend_from_slice(&placed.metric0);
        worn.push(mesh.clone());
        if pieces.copies[i] {
            placed.write_mirrored(&mut copy);
            assert_eq!(sewing.copy_first[i] as usize, start.len(), "the numbering");
            start.extend_from_slice(&copy.positions);
            metric.extend_from_slice(&copy.metric0);
            let mut mirrored = SimMesh::new();
            mesh.write_mirrored(&mut mirrored);
            worn.push(mirrored);
        }
    }
    assert_eq!(start.len(), sewing.vertices as usize, "the vertices");

    let mut found = Loops::new();
    loops(&sew_pieces, &meshes, &sewing, &mut found);
    found.classify(&start);
    let what = format!("{name} {size}");
    let m = check_loops(&sew_pieces, &meshes, seams, &sewing, &found, &what);
    assert_eq!(
        (found.open_chains, found.open_edges),
        (0, 0),
        "{what}: a whole garment has no chain left open"
    );
    assert_eq!(m.closed, m.free, "{what}: every free segment on a loop");

    // The same from buffers that held the loops of another garment.
    let mut again = Loops::new();
    loops(&sew_pieces[..1], &meshes[..1], &Sewing::new(), &mut again);
    loops(&sew_pieces, &meshes, &sewing, &mut again);
    again.classify(&start);
    assert!(again == found, "{what}: the buffers show");

    Looped {
        worn,
        start,
        metric,
        sewing,
        loops: found,
    }
}

/// The rows of a garment: its loops, named from where they are. The loops off the middle
/// plane are the bottoms of the sleeves if the garment has sleeves (they are gathered on
/// the reference bodice), else armholes; of those round the middle the highest is the
/// waist of a skirt or the neckline of a bodice and of a dress, the lowest the hem.
#[allow(clippy::cast_precision_loss)]
fn rows(name: &str, garment: &Looped) -> Vec<Row> {
    let found = &garment.loops;
    let centres: Vec<[f64; 3]> = (0..found.bands.len())
        .map(|k| {
            let ring = found.ring(k);
            let mut sum = [0.0_f64; 3];
            for v in ring {
                let at = garment.start[(v & !BAND_JUMP) as usize];
                for (s, x) in sum.iter_mut().zip(at) {
                    *s += f64::from(x);
                }
            }
            sum.map(|s| s / ring.len() as f64)
        })
        .collect();
    let middle: Vec<usize> = (0..centres.len())
        .filter(|&k| centres[k][0].abs() <= OFF_CENTRE_MM)
        .collect();
    let by_height = |a: &&usize, b: &&usize| centres[**a][1].total_cmp(&centres[**b][1]);
    let highest = middle.iter().max_by(by_height).copied();
    let lowest = middle.iter().min_by(by_height).copied();
    let skirt = name.starts_with("gonna");
    let sleeved = name == "corpetto-manica";
    (0..found.bands.len())
        .map(|k| {
            let rim = if centres[k][0].abs() > OFF_CENTRE_MM {
                if sleeved {
                    Rim::SleeveBottom
                } else {
                    Rim::Armhole
                }
            } else if Some(k) == highest {
                if skirt { Rim::Waist } else { Rim::Neckline }
            } else if Some(k) == lowest {
                Rim::Hem
            } else {
                panic!("{name}: a loop round the middle that is neither the highest nor the lowest")
            };
            let ring = found.ring(k);
            let at = |i: usize| {
                glam::Vec3::from(garment.start[(ring[i % ring.len()] & !BAND_JUMP) as usize])
            };
            let shortest_mm = (0..ring.len())
                .filter(|&i| ring[i] & BAND_JUMP == 0)
                .map(|i| at(i).distance(at(i + 1)))
                .fold(f32::INFINITY, f32::min);
            Row {
                rim,
                shortest_mm,
                entries: found.ring(k).len(),
                jumps: found.jumps(k),
                paper_mm: found.bands[k].rest0,
                tape_mm: found.bands[k].rest1,
                centre: centres[k],
                cosine: found.cosine[k],
                class: found.class[k],
            }
        })
        .collect()
}

/// Packs the garment with its tapes and checks them against the loops and the weight
/// against the two functions of the probes. Returns the tapes packed.
fn pack_and_check(what: &str, garment: &Looped) -> usize {
    let pieces: Vec<PackPiece<'_>> = garment
        .worn
        .iter()
        .map(|mesh| PackPiece { mesh, piece: 0 })
        .collect();
    let input = PackInput {
        pieces: &pieces,
        positions: Positions::Xyz(&garment.start),
        metric0: Metric::F32(&garment.metric),
        links: &garment.sewing.links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_NONE,
    };
    let mut ws = PackWorkspace::new();
    let (mut plain, mut taped) = (Garment::new(), Garment::new());
    pack(&input, &mut ws, &mut plain).expect("a garment");
    pack_taped(&input, &garment.loops, &mut ws, &mut taped).expect("a garment with its tapes");
    taped
        .cloth()
        .check(taped.vertex_count(), &mut Vec::new())
        .unwrap_or_else(|e| panic!("{what}: {e:?}"));

    // The tapes are the loops that have one, in their order.
    let found = &garment.loops;
    let with_tape: Vec<usize> = (0..found.bands.len())
        .filter(|&k| found.class[k].taped())
        .collect();
    assert_eq!(taped.bands.len(), with_tape.len(), "{what}: tapes");
    let mut state = plain.state();
    for (band, &k) in taped.bands.iter().zip(&with_tape) {
        let ring = &taped.band_vertices[band.first as usize..(band.first + band.count) as usize];
        assert_eq!(ring, found.ring(k), "{what}: the loop of tape {k}");
        // D93: the tape of a cord starts as long as its loop is in the pose (the bottom of
        // a sleeve opened ×1.6 and gathered back: about as long as its cord), not as long
        // as its paper; every other tape is its paper from start to end.
        if found.class[k] == LoopClass::Cord {
            let at = |i: usize| {
                let [x, y, z, _] = taped.positions[(ring[i % ring.len()] & !BAND_JUMP) as usize];
                glam::Vec3::new(x, y, z)
            };
            let posed: f32 = (0..ring.len())
                .filter(|&i| ring[i] & BAND_JUMP == 0)
                .map(|i| at(i).distance(at(i + 1)))
                .sum();
            assert_eq!(band.rest0, posed, "{what}: start of the cord {k}");
            assert!(
                band.rest0 < found.bands[k].rest0 && band.rest0 >= 0.9 * band.rest1,
                "{what}: the cord {k} starts {} mm long, its paper is {} and its cord {}",
                band.rest0,
                found.bands[k].rest0,
                band.rest1
            );
        } else {
            assert_eq!(band.rest0, found.bands[k].rest0, "{what}: paper of {k}");
        }
        assert_eq!(band.rest1, found.bands[k].rest1, "{what}: tape of {k}");
        // D90: a cord with the cloth under it would weigh too. No reference garment has
        // one (the only cords are the bottoms of the sleeves, −0.76), so the weight is that
        // of the high loops alone and the bytes are those of before M4-T06c.
        assert!(
            found.class[k] != LoopClass::Cord || found.cosine[k] < 0.5,
            "{what}: a high cord {k}, {}",
            found.cosine[k]
        );
        if found.class[k] == LoopClass::High {
            // `weigh` of `common/sim_probe.rs`.
            band_areas(ring, band.rest0, BAND_CLOTH_MM, |v, mm2| {
                state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
            });
        }
    }
    for (v, (packed, weighed)) in taped.positions.iter().zip(&state.pos).enumerate() {
        assert_eq!(
            packed[3].to_bits(),
            weighed.w.to_bits(),
            "{what}: the weight of vertex {v}"
        );
    }
    // Nothing else changes, and a second packing in the same buffers is the same bytes.
    for (k, (a, b)) in plain
        .bytes()
        .all()
        .iter()
        .zip(taped.bytes().all())
        .enumerate()
    {
        // The positions carry the weight of the high loops; the two last are the tapes.
        let changes = match k {
            0 => found.class.contains(&LoopClass::High),
            12 | 13 => !with_tape.is_empty(),
            _ => false,
        };
        assert_eq!(*a != b, changes, "{what}: buffer {k}");
    }
    let mut again = plain.clone();
    pack_taped(&input, &garment.loops, &mut ws, &mut again).expect("again");
    assert!(again == taped, "{what}: the buffers show");
    taped.bands.len()
}

#[test]
fn the_loops_of_the_reference_garments_are_in_the_classes_of_d83() {
    let mut ws = (MeshWorkspace::new(), PlaceWorkspace::new());
    let mut table = String::new();
    let mut broken = Vec::new();
    for (name, json) in GARMENTS {
        for size in SIZES {
            let garment = looped(name, size, json, &mut ws);
            let what = format!("{name} {size}");
            let tapes = pack_and_check(&what, &garment);
            let rows = rows(name, &garment);
            assert_eq!(
                tapes,
                rows.iter().filter(|r| r.class.taped()).count(),
                "{what}: tapes packed"
            );
            for row in &rows {
                let near = (row.cosine - HIGH_COSINE).abs() < GUARD && row.class != LoopClass::Cord;
                let unexpected = row.class != row.rim.expected();
                writeln!(
                    table,
                    "| {name} | {size} | {:?} | {} | {} | {:.1} | {:.1} | {:.1} | {:.0} / {:.0} / {:.0} | {:+.3} | {:?} |{}",
                    row.rim,
                    row.entries,
                    row.jumps,
                    row.paper_mm,
                    row.tape_mm,
                    row.shortest_mm,
                    row.centre[0],
                    row.centre[1],
                    row.centre[2],
                    row.cosine,
                    row.class,
                    match (unexpected, near) {
                        (true, _) => " **not the class of D83**",
                        (false, true) => " **within 0.1 of the threshold**",
                        _ => "",
                    }
                )
                .expect("a string");
                assert!(
                    !row.class.taped() || row.shortest_mm >= STEP_MIN_MM,
                    "{what} {:?}: a step of {} mm under a tape",
                    row.rim,
                    row.shortest_mm
                );
                if unexpected || near {
                    broken.push(format!(
                        "{what} {:?}: {:?}, cosine {:+.3}",
                        row.rim, row.class, row.cosine
                    ));
                }
            }
        }
    }
    println!(
        "| Garment | Size | Loop | Entries | Seams | Paper mm | Tape mm | Shortest step mm | Centre x / y / z | Cosine | Class |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    print!("{table}");
    assert!(
        broken.is_empty(),
        "the guard of D83 (back to the architect: the threshold does not move): {broken:#?}"
    );
}

/// The two reference garments whose pieces are cut twice with no centre declared (neither
/// on the fold, nor sewn, nor left open): `gonna` and `corpetto`.
const HALVES: [(&str, &str); 2] = [
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
];

/// `gonna` and `corpetto`: nothing joins the traced side to the mirrored one, so the garment
/// is two halves and the border of each half is **one** loop, waist (or neckline), centre
/// front, hem and centre back. D89: half a garment is outside M4 (it falls, R11) and the
/// rule of D83 says what it should of it: a stretch that does not close round the body
/// holds no tension as a ring, so the loop of a half is bare, as the armholes of `corpetto`
/// are. Asserted: two loops round the halves (and two armholes on the bodice), every one
/// bare, no cosine within 0.1 of the threshold, no tape packed and no weight: the bytes of
/// the garment packed without loops (`pack_and_check`).
#[test]
fn the_garments_without_a_centre_have_no_tape() {
    let mut ws = (MeshWorkspace::new(), PlaceWorkspace::new());
    println!(
        "| Garment | Size | Loop | Entries | Seams | Paper mm | x mm | y mm | Cosine | Class |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for (name, json) in HALVES {
        for size in SIZES {
            let garment = looped(name, size, json, &mut ws);
            let what = format!("{name} {size}");
            let tapes = pack_and_check(&what, &garment);
            let found = &garment.loops;
            assert_eq!(tapes, 0, "{what}: a tape on half a garment");
            assert_eq!(
                found.bands.len(),
                if name == "corpetto" { 4 } else { 2 },
                "{what}: a loop round each half, and the armholes of the bodice"
            );
            for k in 0..found.bands.len() {
                let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
                for v in found.ring(k) {
                    let at = garment.start[(v & !BAND_JUMP) as usize];
                    for axis in 0..3 {
                        low[axis] = low[axis].min(at[axis]);
                        high[axis] = high[axis].max(at[axis]);
                    }
                }
                println!(
                    "| {name} | {size} | {k} | {} | {} | {:.1} | {:.0} … {:.0} | {:.0} … {:.0} | {:+.3} | {:?} |",
                    found.ring(k).len(),
                    found.jumps(k),
                    found.bands[k].rest0,
                    low[0],
                    high[0],
                    low[1],
                    high[1],
                    found.cosine[k],
                    found.class[k],
                );
                assert!(
                    (found.cosine[k] - HIGH_COSINE).abs() >= GUARD,
                    "{what}, loop {k}: cosine {:+.3} within {GUARD} of the threshold",
                    found.cosine[k]
                );
                assert_eq!(found.class[k], LoopClass::Bare, "{what}, loop {k}");
                // Each loop on one side of the body: nothing crosses the middle plane.
                assert!(
                    low[0] >= -1.0 || high[0] <= 1.0,
                    "{what}, loop {k}: from x {} to {}",
                    low[0],
                    high[0]
                );
            }
        }
    }
}
