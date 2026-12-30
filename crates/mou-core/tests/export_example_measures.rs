//! The example `export_pattern` with `--measures`: the code path that the proofs of M2 and M3 use for
//! a body that is not a table size. It must write both PDFs and report seams that close.

use std::process::Command;

const MEASURES: &str = "1680,920,760,720,980,400,590,260";

fn run(extra: &[&str], out: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO"))
        .args([
            "run",
            "-q",
            "-p",
            "mou-core",
            "--example",
            "export_pattern",
            "--",
            "gonna",
        ])
        .args(extra)
        .arg("--out")
        .arg(out)
        .output()
        .expect("cargo run")
}

#[test]
fn measures_write_both_pdfs_and_the_seams_close() {
    let out = std::env::temp_dir().join(format!("mou-export-measures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let res = run(&["--measures", MEASURES], &out);
    let stdout = String::from_utf8_lossy(&res.stdout);
    assert!(
        res.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&res.stderr)
    );
    for tag in ["a4", "a0"] {
        let bytes = std::fs::read(out.join(format!("gonna-{tag}.pdf"))).expect("pdf written");
        assert!(bytes.starts_with(b"%PDF-"), "{tag} is a PDF");
    }
    let seams: Vec<&str> = stdout.lines().filter(|l| l.starts_with("seam ")).collect();
    assert!(!seams.is_empty(), "no seam reported:\n{stdout}");
    for l in seams {
        let diff: f64 = l
            .rsplit("diff ")
            .next()
            .and_then(|t| t.trim_end_matches(')').parse().ok())
            .unwrap_or_else(|| panic!("seam line without a diff: {l}"));
        assert!(diff.abs() < 1.0, "seam open by {diff} mm: {l}");
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_wrong_number_of_measures_is_refused() {
    let out = std::env::temp_dir().join("mou-export-measures-bad");
    let res = run(&["--measures", "1,2,3"], &out);
    assert!(!res.status.success());
    assert!(String::from_utf8_lossy(&res.stderr).contains("values needed"));
}
