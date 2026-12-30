//! The rings of free border read on the pattern (M8-T02, `mou_pattern::rings`) against the
//! loops of the simulation (`mou_sim::sew::loops`), on the garments of `tests/golden/` at
//! the sizes 38, 44 and 54: the same rings in the same order, over as many seams, with the
//! same lengths.
//!
//! The lengths are not the same number. A ring adds up the printed polylines; a loop the
//! chords between the vertices of the mesh, which are on that polyline a step (10 mm)
//! apart, and a chord cuts the curve between its ends. So two things are asserted:
//!
//! - with the printed edges measured by the same chords ([`chords_mm`]) the two lengths are
//!   the same to the rounding of f32 ([`ROUND_TOL_MM`]): nothing else is between them;
//! - what the chords cut off is never negative and is at most [`CHORDS_TOL_MM`]: measured
//!   up to 1.87 mm on necklines and armholes, 0.12 mm on hems. The printed length is the
//!   true one.
//!
//! The table is printed with `--nocapture`.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::path::Path;

use glam::DVec2;
use mou_pattern::rings::{Crossing, RingPiece, Rings, rings};
use mou_sim::mesh::{MeshWorkspace, STEP_MM, segments};
use mou_sim::sew::{Loops, Sewing, loops, sew};
use sim_garment::{Pieces, garment};

const SIZES: [u32; 3] = [38, 44, 54];

/// A loop is at most this much shorter than its ring, mm. Measured: 1.868 (the neckline of
/// `corpetto-piega` at 38, 361 mm long).
const CHORDS_TOL_MM: f64 = 2.0;

/// The lengths of the loops are in f32, whose step is 0.00024 mm at 4 m: a ring measured by
/// the chords of the mesh is as long as its loop to within this, mm.
const ROUND_TOL_MM: f64 = 5e-4;

/// The length of the polyline `line`, `len_mm` long, by the chords the mesh of the
/// simulation has on it: vertex `k` of `n + 1` at the fraction `k / n` of its length.
fn chords_mm(line: &[DVec2], len_mm: f64) -> f64 {
    let n = segments(len_mm, STEP_MM);
    let at = |k: u32| {
        let mut left = len_mm * f64::from(k) / f64::from(n);
        for w in line.windows(2) {
            let step = w[0].distance(w[1]);
            if left <= step && step > 0.0 {
                return w[0].lerp(w[1], left / step);
            }
            left -= step;
        }
        *line.last().expect("a line")
    };
    (0..n).map(|k| at(k).distance(at(k + 1))).sum()
}

#[test]
fn the_rings_of_the_pattern_are_the_loops_of_the_simulation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<String> = std::fs::read_dir(&root)
        .expect("the reference garments")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.join("project.json").is_file())
        .map(|path| {
            path.file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert!(names.len() >= 13, "{names:?}");

    let mut ws = MeshWorkspace::new();
    let (mut found, mut worn) = (Rings::new(), Loops::new());
    let mut worst = [0.0_f64; 2];
    let mut rounding = 0.0_f64;
    println!(
        "| Garment | Size | Ring | Edges | Seams | Printed mm | Sewn mm | Loop shorter by mm |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    for name in &names {
        let json = std::fs::read_to_string(root.join(name).join("project.json")).expect("a file");
        for size in SIZES {
            let what = format!("{name} {size}");
            let engine = garment(&json, size);
            let pieces = Pieces::of(&engine);
            let table = engine.scene().pattern.seams();
            let sewn = pieces.sewn(&engine);
            let list: Vec<RingPiece<'_>> = sewn
                .iter()
                .map(|piece| RingPiece {
                    outline: piece.outline,
                    centre: piece.centre,
                    gather: piece.gather,
                    copy: piece.copy,
                })
                .collect();
            rings(table, &list, &mut found);
            assert_eq!(found.missing, 0, "{what}: every piece has its outline");

            let meshes = pieces.meshes(&engine, &mut ws);
            let mut sewing = Sewing::new();
            sew(&sewn, &meshes, &table.seams, &mut sewing);
            loops(&sewn, &meshes, &sewing, &mut worn);

            let open = found.rings.iter().filter(|ring| !ring.closed).count();
            assert_eq!(open, worn.open_chains as usize, "{what}: open chains");
            assert_eq!(found.closed().count(), worn.bands.len(), "{what}: rings");
            for (k, (at, ring)) in found.closed().enumerate() {
                let band = &worn.bands[k];
                let edges = found.edges_of(at);
                let jumps = edges.iter().filter(|e| e.next != Crossing::Along).count();
                assert_eq!(jumps, worn.jumps(k), "{what} {k}: seams crossed");
                let (mut paper, mut tape) = (0.0, 0.0);
                for e in edges {
                    let outline = sewn[e.piece as usize].outline;
                    let mm = chords_mm(outline.edge_points(e.edge as usize), e.printed_mm);
                    paper += mm;
                    tape += mm * e.sewn_mm / e.printed_mm;
                }
                let off = (paper - f64::from(band.rest0))
                    .abs()
                    .max((tape - f64::from(band.rest1)).abs());
                rounding = rounding.max(off);
                let short = [
                    ring.printed_mm - f64::from(band.rest0),
                    ring.sewn_mm - f64::from(band.rest1),
                ];
                println!(
                    "| {name} | {size} | {k} | {} | {jumps} | {:.2} | {:.2} | {:.4} / {:.4} |",
                    edges.len(),
                    ring.printed_mm,
                    ring.sewn_mm,
                    short[0],
                    short[1]
                );
                for mm in short {
                    worst = [worst[0].min(mm), worst[1].max(mm)];
                }
            }
        }
    }
    println!(
        "loop shorter than its ring by {:.5} to {:.5} mm; by the same chords within {rounding:.6} mm",
        worst[0], worst[1]
    );
    assert!(rounding <= ROUND_TOL_MM, "{rounding} mm by the same chords");
    assert!(
        worst[0] >= -ROUND_TOL_MM && worst[1] <= CHORDS_TOL_MM,
        "{worst:?}"
    );
}
