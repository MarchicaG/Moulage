//! Every WGSL file of `mou-sim` goes through the parser and the validator of naga (the one
//! wgpu uses), with no device: it runs where there is no GPU (CI on lavapipe or WARP).
//! M4-1 m4, D73.
//!
//! The files are found on disk (`src/shaders/` and the test shaders under `tests/`), so a new
//! one is checked with no edit here. The crate compiles each file as it is (`include_str!`,
//! no concatenation, no include), so each is checked as it is.

use std::path::{Path, PathBuf};

use naga::valid::{Capabilities, ValidationFlags, Validator};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "wgsl") {
            out.push(path);
        }
    }
}

#[test]
fn every_wgsl_file_parses_and_validates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect(&root.join("src"), &mut files);
    collect(&root.join("tests"), &mut files);
    files.sort();
    assert!(
        files
            .iter()
            .filter(|f| f.starts_with(root.join("src")))
            .count()
            >= 10,
        "the shaders of src/shaders were not found: {files:?}"
    );
    let mut wrong = Vec::new();
    for path in &files {
        let source = std::fs::read_to_string(path).expect("a source");
        let name = path.strip_prefix(root).unwrap_or(path).display();
        match naga::front::wgsl::parse_str(&source) {
            Err(e) => wrong.push(format!("{name}: parse: {}", e.emit_to_string(&source))),
            Ok(module) => {
                if let Err(e) =
                    Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module)
                {
                    wrong.push(format!("{name}: validate: {}", e.emit_to_string(&source)));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
