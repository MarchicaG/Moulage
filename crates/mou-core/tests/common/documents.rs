//! The documents the prints are tried on.

/// Every document of `tests/golden` and the example kept in the app.
pub fn documents() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = vec![root.join("apps/web/src/core/abito-tasche.json")];
    for dir in std::fs::read_dir(root.join("tests/golden")).expect("the golden garments") {
        let dir = dir.expect("a directory").path();
        let files = ["project.json", "esempio.json", "tracciata.json"].map(|f| dir.join(f));
        paths.extend(files.into_iter().filter(|p| p.exists()));
    }
    paths.sort();
    let read = |path: &std::path::PathBuf| {
        let json = std::fs::read_to_string(path).expect("a document");
        let name = path.strip_prefix(&root).expect("inside").display();
        // With `/` on Windows too.
        (name.to_string().replace('\\', "/"), json)
    };
    paths.iter().map(read).collect()
}
