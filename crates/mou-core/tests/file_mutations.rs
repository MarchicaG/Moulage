//! Hostile project files (M5-T07, D110, criterion 5): the valid files of the reference
//! garments, mutated in every way a disk, a download or a hand can break them (bytes changed,
//! truncated, keys removed or doubled, numbers off scale, huge strings, empty arrays, types
//! swapped, another schema). Whatever the mutation, `read_project` gives a valid document or
//! a typed refusal: never a panic, never a document loaded in part. When it gives a
//! document, the engine built on it brings a full update to its end without a panic and
//! without a number that is not finite.
//!
//! The default run is a few hundred cases (about 20 s in release). The criterion asks for
//! 10 000: `PROPTEST_CASES=10000 cargo test --release -p mou-core --test file_mutations`.

#[path = "common/broken_files.rs"]
mod broken_files;

use broken_files::{WAYS, mutate};
use mou_core::file::{BodyStamp, FileError, read_project, write_project};
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, Document, Edit, Engine, Mode, UiUpdate,
};
use proptest::prelude::*;

/// Cases of the default run, when `PROPTEST_CASES` is not set.
const DEFAULT_CASES: u32 = 1800;

/// The bases: golden documents wrapped in the file, the two files kept for ever, and the
/// skirt with a closure on two of its lines (M8-T08).
fn bases() -> &'static [String] {
    static BASES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    BASES.get_or_init(|| {
        let body = Engine::new().body_stamp();
        let mut all: Vec<String> = [
            include_str!("../../../tests/golden/gonna/project.json"),
            include_str!("../../../tests/golden/corpetto-piega/project.json"),
            include_str!("../../../tests/golden/gonna-ruota/project.json"),
        ]
        .iter()
        .map(|bare| {
            let doc: Document = serde_json::from_str(bare).expect("a golden document");
            let mut out = String::new();
            write_project(&doc, body, &mut out);
            out
        })
        .collect();
        all.push(include_str!("../../../tests/files/m3-abito.mou.json").to_owned());
        all.push(include_str!("../../../tests/files/m4-corpetto-manica-seta.mou.json").to_owned());
        let mut doc: Document =
            serde_json::from_str(include_str!("../../../tests/golden/gonna/project.json"))
                .expect("a golden document");
        let curves = doc.lines.curve_ids().to_vec();
        for (curve, mm) in curves.into_iter().zip([Some(220.0), None]) {
            let closure = Some(Closure {
                from: ClosureFrom::Start,
                mm,
                kind: ClosureKind::Zip,
            });
            doc.apply(&Edit::SetClosure { curve, closure })
                .expect("a closure");
        }
        let mut out = String::new();
        write_project(&doc, body, &mut out);
        all.push(out);
        all
    })
}

fn finite(update: &UiUpdate, engine: &Engine) -> Result<(), String> {
    if let Some(p) = &update.pattern {
        if !p.table_mm.iter().all(|x| x.is_finite()) {
            return Err(format!("table {:?}", p.table_mm));
        }
        for s in &p.seams {
            if !s.sewn_mm.iter().all(|x| x.is_finite()) {
                return Err(format!("seam {} sewn {:?}", s.label, s.sewn_mm));
            }
        }
        for piece in &p.pieces {
            for e in &piece.edges {
                if !e.len_mm.is_finite() {
                    return Err(format!("edge of {:?}: {}", piece.id, e.len_mm));
                }
            }
        }
    }
    if engine.pattern_geometry().iter().any(|x| !x.is_finite()) {
        return Err("a geometry value that is not finite".to_owned());
    }
    Ok(())
}

/// What the file gives: a refusal, or a document the engine brings to the end of a full
/// update with finite numbers.
fn check(file: &str, body: BodyStamp) -> Result<(), String> {
    match read_project(file, body) {
        Err(
            FileError::NotJson(_)
            | FileError::NotAProject
            | FileError::Newer { .. }
            | FileError::OtherBody
            | FileError::Invalid(_)
            | FileError::TooLarge { .. },
        ) => Ok(()),
        Ok(doc) => {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument {
                json: file.to_owned(),
            });
            engine.process();
            if engine.document() != &doc {
                // `read_project` does not look at the body mesh (a node on a face that is
                // not there); the engine does, and refuses the file whole: nothing changed.
                let refused = engine
                    .write_update_json()
                    .is_some_and(|j| j.contains("\"reason\":\"invalidDocument\""));
                if !refused || engine.document() != &Document::new_project() {
                    return Err("the engine holds another document than the file read".to_owned());
                }
                return Ok(());
            }
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            engine.settle();
            engine.mark_all_dirty();
            engine.process();
            if let Some(json) = engine.write_update_json() {
                let update: UiUpdate = serde_json::from_str(json)
                    .map_err(|e| format!("an update that does not read back: {e}"))?;
                finite(&update, &engine)?;
            }
            Ok(())
        }
    }
}

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_CASES)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: cases(),
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_mutated_file_is_a_document_or_a_refusal(
        base in 0usize..6,
        op in 0..WAYS,
        a in any::<u64>(),
        b in any::<u64>(),
        c in any::<u64>(),
    ) {
        let body = Engine::new().body_stamp();
        let bases = bases();
        let file = mutate(&bases[base % bases.len()], op, a, b, c);
        if let Err(why) = check(&file, body) {
            let shown: String = file.chars().take(400).collect();
            prop_assert!(false, "{why}\nfile (start): {shown}");
        }
    }
}

/// The bases themselves are valid and give documents.
#[test]
fn the_bases_open() {
    let body = Engine::new().body_stamp();
    for (k, file) in bases().iter().enumerate() {
        assert!(read_project(file, body).is_ok(), "base {k}");
        check(file, body).unwrap_or_else(|e| panic!("base {k}: {e}"));
    }
}
