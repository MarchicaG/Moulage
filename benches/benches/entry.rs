//! `scene/entry_check` (M8-T04, budget 1 ms): "can it be put on?" on the garment of
//! `tests/golden/` that costs most, at size 44, with every seam sewn
//! (`mou_core::scene::entry::check`): a "no", so the bare parts, the borders, the sections and
//! then the search of the seam to open, which weighs every seam that starts at a border. The
//! girths of the body are computed once, when the body changes (`body/passage`), and the rings
//! of border are given.
//!
//! `scene/entry_worn`: the costliest that has an opening, with it, a "yes": what a drag costs that
//! leaves the garment wearable.
//!
//! Before the measure it prints what each reference garment takes, shut.

#[allow(dead_code)]
#[path = "../../crates/mou-core/tests/common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "../../crates/mou-core/tests/common/sim_garment.rs"]
mod sim_garment;

use std::hint::black_box;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use entry_garment::EntryGarment;
use mou_core::scene::entry::{EntryOpenings, EntryWork, Verdict, check};
use mou_core::{CentreKind, Command, CurveId, EdgeKey, Edit, Engine, PieceId};

const SIZE: u32 = 44;
/// A garment, and whether its centres are put on the fold: there one opening is not enough and
/// they are weighed two by two (D186).
const GARMENTS: [(&str, bool); 9] = [
    ("abito", false),
    ("abito-lungo", false),
    ("abito-monospalla", false),
    ("gonna-ruota", false),
    ("pantaloni", false),
    ("tuta", false),
    ("abito", true),
    ("abito-lungo", true),
    ("tuta", true),
];

fn fold(engine: &mut Engine) {
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        for curve in [CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT] {
            let edit = Edit::SetEdgeCentre {
                edge: EdgeKey { piece, curve },
                kind: Some(CentreKind::Fold),
            };
            engine.submit(Command::Edit {
                edit,
                gesture: None,
            });
        }
    }
    engine.settle();
}

fn entry(c: &mut Criterion) {
    let shut = EntryOpenings::default();
    let mut ws = EntryWork::default();
    // Shut, of all; and with its opening, of those that have one.
    let mut slowest: [Option<(f64, EntryGarment, EntryOpenings)>; 2] = [None, None];
    for (name, folded) in GARMENTS {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(&path).expect("a garment");
        let mut engine = sim_garment::garment(&json, SIZE);
        if folded {
            fold(&mut engine);
        }
        let read = EntryGarment::of(&engine);
        let worn = read.worn(&engine);
        let pieces = read.pieces();
        let input = read.input(&pieces, &shut);
        assert_eq!(check(&input, &mut ws).verdict, Verdict::No, "{name}");
        let start = Instant::now();
        for _ in 0..50 {
            black_box(check(black_box(&input), &mut ws));
        }
        let ms = start.elapsed().as_secs_f64() * 1e3 / 50.0;
        println!("{name}, on the fold {folded}: {ms:.3} ms");
        drop(pieces);
        let slower = |old: &Option<(f64, _, _)>| old.as_ref().is_none_or(|(most, ..)| ms > *most);
        if !folded && slower(&slowest[1]) {
            slowest[1] = Some((ms, read.clone(), worn));
        }
        if slower(&slowest[0]) {
            slowest[0] = Some((ms, read, EntryOpenings::default()));
        }
    }
    let mut group = c.benchmark_group("scene");
    for (name, garment, no) in [
        ("entry_check", &slowest[0], true),
        ("entry_worn", &slowest[1], false),
    ] {
        let (_, read, openings) = garment.as_ref().expect("a garment");
        let pieces = read.pieces();
        let input = read.input(&pieces, openings);
        assert_eq!(check(&input, &mut ws).verdict == Verdict::No, no, "{name}");
        group.bench_function(name, |b| {
            b.iter(|| black_box(check(black_box(&input), &mut ws)));
        });
    }
    group.finish();
}

criterion_group!(benches, entry);
criterion_main!(benches);
