//! Exports a reference garment as PDF, for the physical test (M2-T33).
//!
//! ```text
//! cargo run -p mou-core --release --example export_pattern -- gonna --out out/prove/M2
//! cargo run -p mou-core --release --example export_pattern -- gonna-piega --name gonna --out out/prove/M3-b
//! cargo run -p mou-core --release --example export_pattern -- gonna-ruota --out out/prove/M3-c
//! cargo run -p mou-core --release --example export_pattern -- corpetto --size 46
//! cargo run -p mou-core --release --example export_pattern -- gonna --measures 1680,920,760,720,980,400,590,260
//! cargo run -p mou-core --release --example export_pattern -- abito --sizes 42,44,46 --out out/prove/M5-c
//! cargo run -p mou-core --release --example export_pattern -- pantaloni --file esempio.json --out out/prove/M8
//! ```
//!
//! The garment is `gonna` or `corpetto` (the half garments, mirror off), or `gonna-piega` or
//! `corpetto-piega` (traced for the mirror, M3-T20), or `gonna-ruota` (the circle skirt, half a
//! circle, D59): `tests/golden/<garment>/project.json`;
//! `--file` takes another document of that folder (`esempio.json`: with its zip and waistband,
//! M8-T19); the mirror is that of the document. `--name` is the name of the files (default: the garment;
//! the garments of the prove of M3 are `gonna-piega` written as `gonna`). `--measures`
//! takes the eight measurements in mm, in the order of the table: height, bust, underbust,
//! waist, hips, shoulders, arm length, rise. The garment is printed as its document has it:
//! the skirt with its hem lengthened by 400 mm and 30 mm of margin on it. Writes
//! `<name>-a4.pdf` and `<name>-a0.pdf` in `--out` (default `out/prove/M2`). `--sizes` nests
//! those sizes in one PDF (M5-T09) and writes `<name>-42-44-46-a4.pdf` and `…-a0.pdf`. `--lang it`
//! prints in Italian, without it the print is in English (M9).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mou_core::{
    Command, Edit, Engine, Event, FlattenIssueKind, GestureId, Lang, Measurement, Mode, Paper,
    PatternView, UiUpdate,
};

fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

fn settle(engine: &mut Engine) {
    engine.settle();
}

fn edit(engine: &mut Engine, edit: Edit, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::Edit {
        edit,
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
}

fn letter(n: u32) -> String {
    let c = char::from(b'A' + u8::try_from(n % 26).unwrap_or(0));
    if n < 26 {
        c.to_string()
    } else {
        format!("{c}{c}")
    }
}

fn export(engine: &mut Engine, paper: Paper) -> Result<(Vec<u8>, usize), String> {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    settle(engine);
    let pages = full(engine)
        .pattern
        .and_then(|p| p.pages)
        .ok_or("no preview")?;
    if let Some(why) = pages.blocked {
        return Err(format!("print blocked: {why:?}"));
    }
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let bytes = engine.take_export();
    let json = engine.write_update_json().map(str::to_owned);
    if !bytes.starts_with(b"%PDF-") {
        let ev = json
            .and_then(|j| serde_json::from_str::<UiUpdate>(&j).ok())
            .and_then(|u| {
                u.events
                    .into_iter()
                    .find(|e| matches!(e, Event::CommandRejected { .. }))
            });
        return Err(format!("no PDF: {ev:?}"));
    }
    Ok((bytes, pages.sheets.len()))
}

/// The sizes `sizes` nested on `paper`: the bytes and the pages.
fn export_sizes(
    engine: &mut Engine,
    paper: Paper,
    sizes: &[u32],
) -> Result<(Vec<u8>, u32), String> {
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let bytes = engine.take_export();
    let update = engine
        .write_update_json()
        .and_then(|j| serde_json::from_str::<UiUpdate>(j).ok())
        .ok_or("no update")?;
    for e in update.events {
        match e {
            Event::ExportReady { pages, .. } => return Ok((bytes, pages)),
            Event::CommandRejected { .. } => return Err(format!("no PDF: {e:?}")),
            _ => {}
        }
    }
    Err("no event".to_owned())
}

fn report(engine: &mut Engine, garment: &str, size: u32) -> Result<(), String> {
    let update = full(engine);
    let view: PatternView = update.pattern.ok_or("no table")?;
    println!(
        "{garment}, size {size}, table {:.0} x {:.0} mm",
        view.table_mm[0], view.table_mm[1]
    );
    for p in &view.pieces {
        let name = update
            .pieces
            .iter()
            .flat_map(|v| &v.pieces)
            .find(|q| q.id == p.id)
            .map_or("?", |q| q.name.as_str());
        let note = match p.issue {
            Some(FlattenIssueKind::Snug) => "snug",
            Some(FlattenIssueKind::Loose) => "loose",
            Some(_) => "WARNING",
            None => "-",
        };
        println!(
            "piece {name}: {} edges, note {note}, pulls {:.1}%, slack {:.1}%",
            p.edges.len(),
            p.tight_pct,
            p.loose_pct
        );
    }
    for s in &view.seams {
        let len = s.sides.map(|x| {
            view.pieces
                .iter()
                .find(|p| p.id == x.piece)
                .map_or(f64::NAN, |p| p.edges[x.edge as usize].len_mm)
        });
        println!(
            "seam {} {:?}: {:.1} / {:.1} mm (diff {:+.2})",
            letter(s.label),
            s.kind,
            len[0],
            len[1],
            len[1] - len[0]
        );
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let garment = args.next().ok_or(
        "usage: export_pattern <gonna|corpetto|gonna-piega|corpetto-piega|gonna-ruota> [--size N] [--measures a,b,..] [--sizes 42,44,46] [--file FILE] [--name NAME] [--lang en|it] [--out DIR]",
    )?;
    let (mut size, mut measures, mut out) =
        (44u32, None::<Vec<f64>>, PathBuf::from("out/prove/M2"));
    let mut name = garment.clone();
    let mut file = "project.json".to_owned();
    let mut sizes: Vec<u32> = Vec::new();
    let mut lang = Lang::En;
    while let Some(a) = args.next() {
        let v = args.next().ok_or(format!("{a}: value missing"))?;
        match a.as_str() {
            "--size" => size = v.parse().map_err(|e| format!("--size: {e}"))?,
            "--measures" => {
                let m: Result<Vec<f64>, _> = v.split(',').map(str::parse).collect();
                let m = m.map_err(|e| format!("--measures: {e}"))?;
                if m.len() != Measurement::COUNT {
                    return Err(format!("--measures: {} values needed", Measurement::COUNT));
                }
                measures = Some(m);
            }
            "--out" => out = PathBuf::from(v),
            "--name" => name = v,
            "--lang" => {
                lang = match v.as_str() {
                    "en" => Lang::En,
                    "it" => Lang::It,
                    _ => return Err(format!("--lang: en or it, not {v}")),
                }
            }
            "--file" => file = v,
            "--sizes" => {
                let list: Result<Vec<u32>, _> = v.split(',').map(str::parse).collect();
                sizes = list.map_err(|e| format!("--sizes: {e}"))?;
            }
            _ => return Err(format!("unknown option {a}")),
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(&garment)
        .join(&file);
    let json = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    if let Some(m) = &measures {
        for (key, v) in Measurement::ALL.into_iter().zip(m) {
            edit(&mut engine, Edit::SetMeasurement { key, value_mm: *v }, 51);
        }
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);

    report(&mut engine, &garment, size)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    if !sizes.is_empty() {
        let list: Vec<String> = sizes.iter().map(u32::to_string).collect();
        for (paper, tag) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
            let (bytes, pages) = export_sizes(&mut engine, paper, &sizes)?;
            let file = out.join(format!("{name}-{}-{tag}.pdf", list.join("-")));
            std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
            println!("{}: {pages} pages, {} bytes", file.display(), bytes.len());
        }
        return Ok(());
    }
    for (paper, tag) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
        let (bytes, sheets) = export(&mut engine, paper)?;
        let file = out.join(format!("{name}-{tag}.pdf"));
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
        println!("{}: {sheets} sheets, {} bytes", file.display(), bytes.len());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
