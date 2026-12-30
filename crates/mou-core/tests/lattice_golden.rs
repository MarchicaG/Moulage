//! The cut of the lattice of each piece (`scene::lattice`, D188) on every garment of
//! `tests/golden/` at the nine sizes: which pieces are cut like a chessboard, that the choice
//! is the same at every size, and how far the seams are from the limits of the rule, so that
//! a size more or a line dragged a little does not change the lattice of a piece.
//!
//! ```text
//! cargo test -p mou-core --test lattice_golden -- --nocapture
//! ```
#![cfg(not(target_arch = "wasm32"))]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::scene::lattice::{
    BIAS_DIAGONALS, BIAS_LEAN_DEG, BIAS_SEAM_MIN_MM, PLAIN_DIAGONALS, lean_deg, seam_on_the_bias,
};
use mou_pattern::seams::SeamKind;
use sim_garment::{Pieces, garment};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The garments with a long seam on the bias, and the pieces of that seam in the order of
/// the seam table: the two pieces of the skirt. Every other garment of `tests/golden/` has
/// none.
const ON_THE_BIAS: [(&str, [usize; 2]); 6] = [
    ("abito", [2, 3]),
    // The skirt of `abito`: the flounce in its side seam changes no piece.
    ("abito-volant", [2, 3]),
    ("abito-chemisier", [2, 3]),
    ("abito-lungo", [2, 3]),
    ("abito-monospalla", [2, 3]),
    ("gonna-ruota", [0, 1]),
];

/// No long seam of a golden garment leans nearer than this to a limit of the rule, degrees
/// (measured: 2.3°, the inseam of the trousers at 50, at 25.7°; then a sleeve of
/// `corpetto-manica` at 52, 66.7°).
const LEAN_CLEAR_DEG: f64 = 2.0;

/// No seam of a golden garment that leans within the limits, or within [`LEAN_CLEAR_DEG`]
/// of them, is between these lengths, mm (measured: 207 at most, a sleeve of `abito-lungo`
/// at 54, and 419 at least, the skirt of `abito-monospalla`).
const LENGTH_CLEAR_MM: [f64; 2] = [215.0, 400.0];

fn golden() -> Vec<(String, String)> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden");
    let mut found: Vec<(String, String)> = std::fs::read_dir(root)
        .expect("tests/golden")
        .filter_map(|entry| {
            let entry = entry.expect("an entry");
            let json = std::fs::read_to_string(entry.path().join("project.json")).ok()?;
            Some((entry.file_name().into_string().expect("a name"), json))
        })
        .collect();
    found.sort();
    assert!(found.len() >= 13, "{} garments", found.len());
    found
}

#[test]
fn the_skirts_on_the_bias_are_cut_like_a_chessboard_at_every_size() {
    const { assert!(LENGTH_CLEAR_MM[0] < BIAS_SEAM_MIN_MM && BIAS_SEAM_MIN_MM < LENGTH_CLEAR_MM[1]) };
    let (mut nearest, mut longest_short, mut shortest_long) =
        (f64::INFINITY, 0.0_f64, f64::INFINITY);
    for (name, json) in golden() {
        let wanted = ON_THE_BIAS
            .iter()
            .find(|(garment, _)| *garment == name)
            .map_or(&[][..], |(_, pieces)| &pieces[..]);
        for size in SIZES {
            let engine = garment(&json, size);
            let pieces = Pieces::of(&engine);
            let cuts = pieces.cuts(&engine);
            let on: Vec<usize> = (0..cuts.len())
                .filter(|&i| cuts[i] == BIAS_DIAGONALS)
                .collect();
            assert!(
                cuts.iter()
                    .all(|c| *c == BIAS_DIAGONALS || *c == PLAIN_DIAGONALS),
                "{name} {size}"
            );
            assert_eq!(
                on, wanted,
                "{name} {size}: the pieces cut like a chessboard"
            );

            // How far from the limits.
            let pattern = &engine.scene().pattern;
            let sewn = pieces.sewn(&engine);
            for seam in &pattern.seams().seams {
                if seam.kind != SeamKind::Join {
                    continue;
                }
                for side in &seam.sides {
                    let outline = sewn[side.piece as usize].outline;
                    let edge = &outline.edges[side.edge as usize];
                    let from = outline.points[edge.line.start as usize];
                    let to = outline.points[edge.line.end as usize - 1];
                    let lean = lean_deg(to - from);
                    let what = format!(
                        "{name} {size}, seam {} on piece {}: {:.0} mm leaning {lean:.1}°",
                        seam.label, side.piece, edge.len_mm
                    );
                    let off = (lean - BIAS_LEAN_DEG[0])
                        .abs()
                        .min((lean - BIAS_LEAN_DEG[1]).abs());
                    let within = lean > BIAS_LEAN_DEG[0] - LEAN_CLEAR_DEG
                        && lean < BIAS_LEAN_DEG[1] + LEAN_CLEAR_DEG;
                    if edge.len_mm >= BIAS_SEAM_MIN_MM {
                        nearest = nearest.min(off);
                        assert!(off >= LEAN_CLEAR_DEG, "{what}: {off:.1}° from a limit");
                    }
                    if within {
                        if edge.len_mm < BIAS_SEAM_MIN_MM {
                            longest_short = longest_short.max(edge.len_mm);
                        } else {
                            shortest_long = shortest_long.min(edge.len_mm);
                        }
                        assert!(
                            edge.len_mm <= LENGTH_CLEAR_MM[0] || edge.len_mm >= LENGTH_CLEAR_MM[1],
                            "{what}: near the least length"
                        );
                    }
                    // What the rule says of the stretch is what the cut of its piece says.
                    if seam_on_the_bias(edge.len_mm, from, to) {
                        assert_eq!(cuts[side.piece as usize], BIAS_DIAGONALS, "{what}");
                    }
                }
            }
        }
    }
    println!(
        "the long seam nearest to a limit is {nearest:.1}° from it; of the seams that lean \
         within the limits or {LEAN_CLEAR_DEG}° of them, the longest that is short is \
         {longest_short:.0} mm and the shortest that is long {shortest_long:.0} mm"
    );
}
