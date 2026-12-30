//! Writes the fixtures of `mou-pattern/tests/data/fabric/` (M5-T11, review M5-1 m13): what the
//! engine has, once the pattern is settled, for the golden garments at 38, 44 and 54: the
//! cutting line of every piece with its fold, whether it is a mirrored pair, the seam table
//! and whether a hem is there. `mou-pattern` cannot open a document, so they are made here.
//! The format is described in `crates/mou-pattern/tests/fabric_common/mod.rs`.
//!
//! ```text
//! cargo run -p mou-core --release --example dump_fabric                  # rewrites the files
//! cargo run -p mou-core --release --example dump_fabric -- --check       # compares, writes nothing
//! cargo run -p mou-core --release --example dump_fabric -- --out <dir>   # writes elsewhere
//! ```
//!
//! They are geometry, not expectations: run it again when a golden garment or the flattening
//! changes a lot, and look at the diff.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mou_core::{Command, Copies, Engine, GestureId, Mode};
use mou_pattern::seams::SeamKind;

const GARMENTS: [&str; 4] = ["gonna", "abito", "corpetto-manica", "gonna-ruota"];
const SIZES: [u32; 3] = [38, 44, 54];

fn dump(garment: &str, size: u32, root: &Path) -> String {
    let path = root.join("tests/golden").join(garment).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{garment}");
    let pattern = &engine.scene().pattern;
    let doc = engine.document();
    let mut out = String::new();
    let _ = writeln!(out, "# {garment} {size}: dumped from the engine (M5-T11)");
    let _ = writeln!(out, "hem {}", u8::from(pattern.has_hem()));
    for id in pattern.seam_pieces() {
        let cut = pattern.cut_line(id).expect("a cutting line");
        let name = doc.pieces.get(id).expect("the piece").name;
        let name = name.split_whitespace().collect::<Vec<_>>().join("_");
        let pair = doc.mirrored.copies(id) == Copies::MirroredPair;
        let fold = cut.fold.map_or_else(
            || "-".to_owned(),
            |[a, b]| format!("{} {} {} {}", a.x, a.y, b.x, b.y),
        );
        let _ = writeln!(
            out,
            "piece {name} {} {} {fold}",
            u8::from(pair),
            cut.points.len()
        );
        for p in &cut.points {
            let _ = writeln!(out, "{} {}", p.x, p.y);
        }
    }
    let table = pattern.seams();
    for s in &table.seams {
        let kind = if s.kind == SeamKind::Dart { 'D' } else { 'J' };
        let _ = write!(out, "seam {} {kind}", s.label);
        for side in &s.sides {
            let _ = write!(
                out,
                " {} {} {} {}",
                side.piece,
                side.edge,
                u8::from(side.reversed),
                u8::from(side.twin)
            );
        }
        let _ = writeln!(
            out,
            " {} {} {} {} {}",
            s.len_mm[0], s.len_mm[1], s.fullness[0], s.fullness[1], s.run
        );
    }
    for r in &table.runs {
        let _ = writeln!(out, "run {} {} {}", r.curve, r.seams.start, r.seams.end);
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map_or_else(
            || root.join("crates/mou-pattern/tests/data/fabric"),
            PathBuf::from,
        );
    let mut different = 0;
    for garment in GARMENTS {
        for size in SIZES {
            let text = dump(garment, size, &root);
            let path = dir.join(format!("{garment}-{size}.txt"));
            if check {
                let old = std::fs::read_to_string(&path).unwrap_or_default();
                if old == text {
                    println!("{garment} {size}: same");
                } else {
                    different += 1;
                    let at = old.lines().zip(text.lines()).position(|(a, b)| a != b);
                    println!(
                        "{garment} {size}: DIFFERENT ({} lines against {}, first at line {:?})",
                        old.lines().count(),
                        text.lines().count(),
                        at.map(|i| i + 1)
                    );
                }
            } else {
                std::fs::create_dir_all(&dir).expect("a directory");
                std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            }
        }
    }
    if different == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
