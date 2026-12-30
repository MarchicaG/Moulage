//! `io/pdf_a4` (budget 50 ms; M2-T29): the PDF of the reference bodice of `tests/golden/` at
//! size 44 on A4 tiles, notches and seam table as the print has them, into a buffer that
//! has already grown. What the export runs when "A4 da unire" is pressed, after the
//! pattern is settled.

// The recipes of the reference garments, to replay the bodice (`lines` is a module of them).
#[path = "../../crates/mou-core/tests/common/lines.rs"]
mod lines;

#[allow(dead_code, unexpected_cfgs, clippy::duplicate_mod)]
#[path = "../../crates/mou-core/examples/make_golden.rs"]
mod make_golden;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use mou_core::pieces::{Copies, EdgeKey};
use mou_core::{CurveId, Document, Engine};
use mou_io::lang::Lang;
use mou_io::pdf::{PrintMeta, write_pdf};
use mou_pattern::allowance::notch_marks;
use mou_pattern::piece::RimKind;
use mou_pattern::sheet::{Paper, PrintPiece, Sheet, SheetWorkspace, layout};

#[allow(clippy::too_many_lines)]
fn pdf_a4(c: &mut Criterion) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    make_golden::replay(&mut engine, &doc);
    engine.submit(mou_core::Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    engine.settle();
    let scene = &engine.scene().pattern;
    let seams = scene.seams();
    let document = engine.document();

    // The pieces as the print has them: outline, cut line, notches, in the order of the seams.
    let mut parts = Vec::new();
    for (k, id) in scene.seam_pieces().enumerate() {
        let piece = scene.hemmed(id).expect("an outline").clone();
        let cut = scene.cut_line(id).expect("a cut line").clone();
        let widths: Vec<f64> = piece
            .edges
            .iter()
            .map(|e| match e.kind {
                RimKind::Dart => 0.0,
                _ => document.edges.allowance(EdgeKey {
                    piece: id,
                    curve: CurveId(e.curve),
                }),
            })
            .collect();
        let mut marks = Vec::new();
        notch_marks(&piece, &widths, &cut, seams.notches_of(k), &mut marks);
        let name = document
            .pieces
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.to_owned())
            .expect("a piece");
        let mirrored = document.mirrored.copies(id) == Copies::MirroredPair;
        parts.push((name, piece, cut, marks, mirrored));
    }
    let pieces: Vec<PrintPiece<'_>> = parts
        .iter()
        .map(|(name, piece, cut, marks, mirrored)| PrintPiece {
            piece,
            cut_line: cut,
            notches: marks,
            name,
            mirrored_pair: *mirrored,
            centre: &[],
            gather: &[],
        })
        .collect();
    let mut sheet = Sheet::new();
    layout(
        &pieces,
        Paper::A4Tiled,
        &mut SheetWorkspace::new(),
        &mut sheet,
    )
    .expect("a layout");
    let meta = PrintMeta {
        lang: Lang::It,
        title: "Corpetto",
        size_label: "Taglia 44",
        body: &[],
        centres: &[],
        hem: false,
        openings: &[],
        entry: None,
        edging: &[],
        zips: &mou_io::pdf::Zips::NONE,
        slits: &mou_io::pdf::Zips::NONE,
        bands: &mou_io::pdf::Bands::NONE,
        facings: &mou_io::pdf::Facings::NONE,
        pockets: &mou_io::pdf::Pockets::NONE,
        laps: &mou_io::pdf::Laps::NONE,
        flies: &mou_io::pdf::Flies::NONE,
        collars: &mou_io::pdf::Collars::NONE,
        flounces: &mou_io::pdf::Flounces::NONE,
    };
    let mut out = Vec::new();
    write_pdf(&pieces, seams, &sheet, &meta, &mut out).expect("a pdf");
    println!(
        "io/pdf_a4: {} pieces, {} pages, {} bytes",
        pieces.len(),
        sheet.pages.len() + 1,
        out.len()
    );
    let mut group = c.benchmark_group("io");
    group.bench_function("pdf_a4", |b| {
        b.iter(|| {
            let done = write_pdf(
                black_box(&pieces),
                black_box(seams),
                black_box(&sheet),
                black_box(&meta),
                &mut out,
            );
            black_box((done.is_ok(), out.len()))
        });
    });
    group.finish();
}

criterion_group!(benches, pdf_a4);
criterion_main!(benches);
