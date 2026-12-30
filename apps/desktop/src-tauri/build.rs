fn main() {
    // Every app command is listed, so each needs a permission in `capabilities/`: the page gets
    // only the file commands. The smoke ones exist only with the `smoke` feature (their permission
    // comes with `tauri.smoke.conf.json`).
    const PRODUCT: &[&str] = &["file_save", "file_open", "file_stamp", "file_relink"];
    const WITH_SMOKE: &[&str] = &[
        "file_save",
        "file_open",
        "file_stamp",
        "file_relink",
        "smoke_report",
        "smoke_log",
        "smoke_files",
    ];
    let commands = if std::env::var_os("CARGO_FEATURE_SMOKE").is_some() {
        WITH_SMOKE
    } else {
        PRODUCT
    };
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(commands)),
    )
    .expect("failed to run the Tauri build script");
}
