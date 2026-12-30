//! File commands of the shell: the only way the page reads or writes the disk.
//!
//! The page never names an arbitrary path: `file_save` with a path accepts only one the shell
//! itself handed out before (chosen in the system dialog, opened, dropped or given by the smoke).
//! Bytes travel as standard base64 (with padding): the same call serves the text of a project
//! and the binary PDF, and the page needs no JSON array of numbers.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Largest file the shell opens (a project is text of a few MB at most).
pub const MAX_OPEN_BYTES: u64 = 64 * 1024 * 1024;

/// A typed error for the page: the kind and the facts. The sentence is in the catalog of the page
/// (`shell.error` in `i18n/`), in its language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileError {
    pub kind: Kind,
    /// The name of the file, empty where it says nothing.
    pub name: String,
    /// The words of the system for a disk error, else empty.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The folder or the file cannot be written.
    NotWritable,
    /// The file was changed outside Moulage since the last read or write: it is not rewritten.
    Changed,
    /// The file is no longer there (moved or deleted since the last save): ask "Salva con nome".
    Gone,
    /// The path is not valid, or not one the shell handed out.
    BadPath,
    /// What was dropped cannot be a project (another kind of file, a folder).
    NotAProject,
    /// The file is larger than [`MAX_OPEN_BYTES`].
    TooLarge,
    /// The file is not UTF-8 text.
    NotUtf8,
    /// The bytes sent by the page are not valid base64.
    BadData,
    /// Any other disk error.
    Io,
}

impl Kind {
    /// Every variant, for the test that compares them with the list of the page.
    #[cfg(test)]
    const ALL: [Kind; 9] = [
        Kind::NotWritable,
        Kind::Changed,
        Kind::Gone,
        Kind::BadPath,
        Kind::NotAProject,
        Kind::TooLarge,
        Kind::NotUtf8,
        Kind::BadData,
        Kind::Io,
    ];
}

impl FileError {
    /// An error whose sentence needs no fact.
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            name: String::new(),
            detail: String::new(),
        }
    }

    fn from_io(e: &std::io::Error, path: &Path) -> Self {
        let kind = match e.kind() {
            ErrorKind::NotFound => Kind::Gone,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Kind::NotWritable,
            _ => Kind::Io,
        };
        Self {
            kind,
            name: name_of(path),
            detail: if kind == Kind::Io {
                e.to_string()
            } else {
                String::new()
            },
        }
    }
}

/// The last part of `path`, or the whole of it if it has none.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// A file read for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opened {
    pub path: String,
    pub content: String,
}

/// Where the paths come from: the system dialogs, or a fixed folder in smoke mode.
pub trait Picker {
    /// `None` if the user cancels.
    fn save(&self, name: &str) -> Option<PathBuf>;
    fn open(&self) -> Option<PathBuf>;
}

/// What the shell saw of a file at its last read or write: modification time and length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl Stamp {
    /// Of the file as it is now (through a symbolic link: the real file), `None` if it cannot be read.
    fn of(path: &Path) -> Option<Self> {
        let m = fs::metadata(path).ok()?;
        Some(Self {
            modified: m.modified().ok(),
            len: m.len(),
        })
    }
}

/// A [`Stamp`] as the page keeps it between runs: nanoseconds since the epoch as text (a JS number
/// would lose digits) and the length. The page does not read it, it only hands it back to `file_relink`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct PageStamp {
    pub modified: Option<String>,
    pub len: u64,
}

impl Stamp {
    fn to_page(self) -> PageStamp {
        PageStamp {
            modified: self
                .modified
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos().to_string()),
            len: self.len,
        }
    }

    fn from_page(p: &PageStamp) -> Option<Self> {
        let modified = match &p.modified {
            None => None,
            Some(n) => Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(n.parse().ok()?)),
        };
        Some(Self {
            modified,
            len: p.len,
        })
    }
}

/// Paths the page may write to, each with the stamp of the file at the last read or write.
#[derive(Default)]
pub struct Allowed(Mutex<HashMap<PathBuf, Option<Stamp>>>);

impl Allowed {
    /// Allows `path` with no stamp: a rewrite is refused until the file is read or written by the shell.
    pub fn allow(&self, path: &Path) {
        if let Ok(mut map) = self.0.lock() {
            map.entry(path.to_path_buf()).or_insert(None);
        }
    }

    fn allow_stamped(&self, path: &Path, stamp: Option<Stamp>) {
        if let Ok(mut map) = self.0.lock() {
            map.insert(path.to_path_buf(), stamp);
        }
    }

    /// What the shell saw of `path` at its last read or write, for the page to keep across a restart
    /// (not the disk now: a change outside after our write must stay visible).
    fn seen(&self, path: &Path) -> Option<PageStamp> {
        let map = self.0.lock().ok()?;
        map.get(path).copied().flatten().map(Stamp::to_page)
    }

    fn contains(&self, path: &Path) -> bool {
        self.0.lock().is_ok_and(|map| map.contains_key(path))
    }

    /// True if the file is not as the shell last saw it (or was never seen).
    fn changed(&self, path: &Path) -> bool {
        let seen = self.0.lock().ok().and_then(|map| map.get(path).copied());
        match (seen.flatten(), Stamp::of(path)) {
            (Some(seen), Some(now)) => seen != now,
            _ => true,
        }
    }
}

/// Temporary files of a stopped write (`.name.pid.tmp`) older than this are removed.
const STALE_TMP: Duration = Duration::from_secs(60);

/// Removes the `.name.<pid>.tmp` files a stopped write left next to `path` (not ours, not recent).
fn clean_stale_tmp(dir: &Path, name: &str, own: &Path) {
    let prefix = format!(".{name}.");
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let file = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = file
            .strip_prefix(&prefix)
            .and_then(|r| r.strip_suffix(".tmp"))
        else {
            continue;
        };
        if p == own || pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > STALE_TMP);
        if old {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Writes `bytes` to `path` through a temporary file in the same folder and a rename: a crash
/// leaves the old file or the new one, never half of one. A symbolic link is followed (the real
/// file is replaced, the link stays), the permissions of the old file are kept, the folder is
/// synced after the rename and the temporary files of earlier stopped writes are removed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    // The real file behind a link; a path that does not exist yet stays as it is.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| FileError::new(Kind::BadPath))?;
    let name = target
        .file_name()
        .ok_or_else(|| FileError::new(Kind::BadPath))?;
    let name = name.to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    clean_stale_tmp(dir, &name, &tmp);
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        if let Ok(old) = fs::metadata(&target) {
            // Best effort: some file systems refuse; the file is then as the system creates it.
            let _ = f.set_permissions(old.permissions());
        }
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, &target)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(FileError::from_io(&e, path));
    }
    // Makes the rename durable. Not possible on every system (Windows): then nothing to do.
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Reads a text file for the page: size and UTF-8 are checked.
pub fn read_text(path: &Path) -> Result<String, FileError> {
    let meta = fs::metadata(path).map_err(|e| FileError::from_io(&e, path))?;
    if !meta.is_file() {
        return Err(FileError::new(Kind::NotAProject));
    }
    if meta.len() > MAX_OPEN_BYTES {
        return Err(FileError::new(Kind::TooLarge));
    }
    let bytes = fs::read(path).map_err(|e| FileError::from_io(&e, path))?;
    String::from_utf8(bytes).map_err(|_| FileError::new(Kind::NotUtf8))
}

/// `file_save`: see the signature in `main.rs`.
pub fn save(
    picker: &impl Picker,
    allowed: &Allowed,
    path: Option<&str>,
    name: &str,
    bytes_b64: &str,
) -> Result<Option<String>, FileError> {
    let bytes = STANDARD
        .decode(bytes_b64)
        .map_err(|_| FileError::new(Kind::BadData))?;
    let target = if let Some(p) = path {
        let p = PathBuf::from(p);
        if !p.is_absolute() || !allowed.contains(&p) {
            return Err(FileError::new(Kind::BadPath));
        }
        // Rewriting means the file is still there; if not, the page must ask again.
        if !p.is_file() {
            return Err(FileError {
                name: name_of(&p),
                ..FileError::new(Kind::Gone)
            });
        }
        // Never over what someone else wrote meanwhile (second instance, synchronisation).
        if allowed.changed(&p) {
            return Err(FileError::new(Kind::Changed));
        }
        p
    } else {
        let Some(p) = picker.save(name) else {
            return Ok(None);
        };
        allowed.allow(&p);
        p
    };
    write_atomic(&target, &bytes)?;
    allowed.allow_stamped(&target, Stamp::of(&target));
    Ok(Some(target.to_string_lossy().into_owned()))
}

/// `file_stamp`: what the shell last saw of a path it gave, or `None`.
pub fn stamp(allowed: &Allowed, path: &str) -> Option<PageStamp> {
    allowed.seen(Path::new(path))
}

/// `file_relink`: after a restart, allows again the file the work was tied to, with the stamp the
/// shell reported before. The file is not read: if it differs from the stamp, "Salva" answers
/// `changed`. Only an absolute path of a `.json` file is accepted.
pub fn relink(allowed: &Allowed, path: &str, stamp: &PageStamp) -> Result<(), FileError> {
    let p = PathBuf::from(path);
    if !p.is_absolute() || !is_json(&p) {
        return Err(FileError::new(Kind::BadPath));
    }
    let stamp = Stamp::from_page(stamp).ok_or_else(|| FileError::new(Kind::BadPath))?;
    allowed.allow_stamped(&p, Some(stamp));
    Ok(())
}

/// `file_open`.
pub fn open(picker: &impl Picker, allowed: &Allowed) -> Result<Option<Opened>, FileError> {
    let Some(p) = picker.open() else {
        return Ok(None);
    };
    let stamp = Stamp::of(&p);
    let content = read_text(&p)?;
    allowed.allow_stamped(&p, stamp);
    Ok(Some(Opened {
        path: p.to_string_lossy().into_owned(),
        content,
    }))
}

/// Reads a file arrived by drop or by "open with" and allows saving back to it.
pub fn open_path(allowed: &Allowed, path: &Path) -> Result<Opened, FileError> {
    let stamp = Stamp::of(path);
    let content = read_text(path)?;
    allowed.allow_stamped(path, stamp);
    Ok(Opened {
        path: path.to_string_lossy().into_owned(),
        content,
    })
}

/// True for a project file: `.mou.json` (case-insensitive).
pub fn is_project(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(".mou.json"))
}

/// True for a file the window may try as a project: any `.json` (the open dialog filters on `json`
/// too); the core refuses what is not a project, with its own words.
pub fn is_json(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

/// What a dropped file that cannot be a project is told.
pub fn not_a_project() -> FileError {
    FileError::new(Kind::NotAProject)
}

#[cfg(any(feature = "smoke", test))]
/// Smoke modes `MOU_SMOKE=file` and `MOU_SMOKE=window-file`: no dialog, the folder comes from
/// `MOU_SMOKE_DIR`. Saving puts `name` in the folder; opening takes the first `.mou.json` in it.
pub struct Fixed(pub PathBuf);

#[cfg(feature = "smoke")]
impl Fixed {
    /// The hook of the window smoke: `Some` only with `MOU_SMOKE=window-file` and a folder.
    /// Any other value of `MOU_SMOKE` (or none: the normal app) keeps the system dialogs.
    pub fn from_env(mode: Option<&str>, dir: Option<std::ffi::OsString>) -> Option<Self> {
        match (mode, dir) {
            (Some("window-file"), Some(d)) if !d.is_empty() => Some(Self(PathBuf::from(d))),
            _ => None,
        }
    }
}

#[cfg(any(feature = "smoke", test))]
impl Picker for Fixed {
    fn save(&self, name: &str) -> Option<PathBuf> {
        // Like a user who picks another name when the file is there: never over a file of the folder.
        let name = Path::new(name).file_name()?;
        let first = self.0.join(name);
        if !first.exists() {
            return Some(first);
        }
        let full = name.to_str()?;
        let at = full
            .to_ascii_lowercase()
            .rfind(".mou.json")
            .or_else(|| full.rfind('.'))
            .unwrap_or(full.len());
        let (stem, tail) = full.split_at(at);
        (2..10_000)
            .map(|n| self.0.join(format!("{stem} ({n}){tail}")))
            .find(|p| !p.exists())
    }
    fn open(&self) -> Option<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(&self.0)
            .ok()?
            .filter_map(|d| d.ok().map(|d| d.path()))
            .filter(|p| is_project(p))
            .collect();
        found.sort();
        found.into_iter().next()
    }
}

#[cfg(feature = "smoke")]
/// A file of the smoke folder as the window smoke sees it (`text` only for a project).
#[derive(Debug, Serialize)]
pub struct SmokeFile {
    pub name: String,
    pub len: u64,
    pub text: Option<String>,
    pub pdf: bool,
    /// The last bytes (blank space aside) are `%%EOF`: the file is whole.
    pub eof: bool,
    /// `/Type /Page` objects of a PDF (the pages), `None` for another file.
    pub pages: Option<u32>,
}

#[cfg(feature = "smoke")]
/// The pages of a PDF written by the app: its page objects, not the `/Type /Pages` node.
fn pdf_pages(bytes: &[u8]) -> u32 {
    let text = String::from_utf8_lossy(bytes);
    let n = text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(feature = "smoke")]
/// The files of the smoke folder, hidden temporary files included (there must be none).
pub fn smoke_files(dir: &Path) -> Result<Vec<SmokeFile>, String> {
    let mut out = Vec::new();
    for d in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let d = d.map_err(|e| e.to_string())?;
        let path = d.path();
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        out.push(SmokeFile {
            name: d.file_name().to_string_lossy().into_owned(),
            len: bytes.len() as u64,
            pdf: bytes.starts_with(b"%PDF-"),
            eof: bytes.trim_ascii_end().ends_with(b"%%EOF"),
            pages: bytes.starts_with(b"%PDF-").then(|| pdf_pages(&bytes)),
            text: if is_project(&path) {
                String::from_utf8(bytes).ok()
            } else {
                None
            },
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(feature = "smoke")]
/// The file smoke, without window: save as, reopen, save again on the same file, PDF.
/// Returns what it did, or why it failed.
pub fn smoke(dir: &Path) -> Result<String, String> {
    let picker = Fixed(dir.to_path_buf());
    let allowed = Allowed::default();
    let enc = |b: &[u8]| STANDARD.encode(b);
    let e = |x: FileError| format!("{:?}: {}", x.kind, x.detail);
    let v1 = "{\"v\":1}";
    let p1 = save(
        &picker,
        &allowed,
        None,
        "smoke.mou.json",
        &enc(v1.as_bytes()),
    )
    .map_err(e)?
    .ok_or("save as cancelled")?;
    let opened = open(&picker, &allowed)
        .map_err(e)?
        .ok_or("open cancelled")?;
    if opened.content != v1 || opened.path != p1 {
        return Err("reopened file differs from what was saved".into());
    }
    let v2 = "{\"v\":2}";
    let p2 = save(
        &picker,
        &allowed,
        Some(&p1),
        "smoke.mou.json",
        &enc(v2.as_bytes()),
    )
    .map_err(e)?
    .ok_or("rewrite returned no path")?;
    if p2 != p1 || read_text(Path::new(&p1)).map_err(e)? != v2 {
        return Err("second save did not rewrite the same file".into());
    }
    let pdf = b"%PDF-1.4\n\xff\x00\xfe binary\n%%EOF\n";
    let pp = save(&picker, &allowed, None, "smoke.pdf", &enc(pdf))
        .map_err(e)?
        .ok_or("pdf cancelled")?;
    if fs::read(&pp).map_err(|x| x.to_string())? != pdf {
        return Err("pdf bytes differ".into());
    }
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|x| x.to_string())?
        .filter_map(|d| d.ok().map(|d| d.file_name().to_string_lossy().into_owned()))
        .collect();
    names.sort();
    if names != ["smoke.mou.json", "smoke.pdf"] {
        return Err(format!("unexpected files in the folder: {names:?}"));
    }
    Ok(format!("saved {p1}, reopened, rewritten, pdf {pp}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cancel;
    impl Picker for Cancel {
        fn save(&self, _: &str) -> Option<PathBuf> {
            None
        }
        fn open(&self) -> Option<PathBuf> {
            None
        }
    }

    fn b64(s: &[u8]) -> String {
        STANDARD.encode(s)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[cfg(feature = "smoke")]
    #[test]
    fn smoke_passes_in_a_temp_folder() {
        let d = tempfile::tempdir().unwrap();
        smoke(d.path()).unwrap();
    }

    #[test]
    fn cancel_gives_none() {
        let a = Allowed::default();
        assert_eq!(save(&Cancel, &a, None, "a.mou.json", &b64(b"x")), Ok(None));
        assert_eq!(open(&Cancel, &a), Ok(None));
    }

    #[test]
    fn rewrite_leaves_one_file_and_no_temp() {
        let d = tempfile::tempdir().unwrap();
        let pick = Fixed(d.path().to_path_buf());
        let a = Allowed::default();
        let p = save(&pick, &a, None, "a.mou.json", &b64(b"one"))
            .unwrap()
            .unwrap();
        save(&pick, &a, Some(&p), "a.mou.json", &b64(b"two")).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(names(d.path()), ["a.mou.json"]);
    }

    #[test]
    fn binary_bytes_survive() {
        let d = tempfile::tempdir().unwrap();
        let a = Allowed::default();
        let data: Vec<u8> = (0..=255).collect();
        let p = save(&Fixed(d.path().into()), &a, None, "a.pdf", &b64(&data))
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(p).unwrap(), data);
    }

    #[test]
    fn a_path_the_shell_never_gave_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.mou.json");
        fs::write(&f, "x").unwrap();
        let a = Allowed::default();
        let err = save(&Cancel, &a, f.to_str(), "x", &b64(b"y")).unwrap_err();
        assert_eq!(err.kind, Kind::BadPath);
        assert_eq!(fs::read_to_string(&f).unwrap(), "x");
        let err = save(&Cancel, &a, Some("relative.json"), "x", &b64(b"y")).unwrap_err();
        assert_eq!(err.kind, Kind::BadPath);
    }

    #[test]
    fn a_vanished_file_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let pick = Fixed(d.path().to_path_buf());
        let a = Allowed::default();
        let p = save(&pick, &a, None, "a.mou.json", &b64(b"one"))
            .unwrap()
            .unwrap();
        fs::remove_file(&p).unwrap();
        let err = save(&pick, &a, Some(&p), "a.mou.json", &b64(b"two")).unwrap_err();
        assert_eq!(err.kind, Kind::Gone);
        assert!(!Path::new(&p).exists(), "no file is recreated");
    }

    #[test]
    fn a_missing_folder_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let gone = d.path().join("nope").join("a.json");
        assert_eq!(write_atomic(&gone, b"x").unwrap_err().kind, Kind::Gone);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_reported() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let r = write_atomic(&d.path().join("a.json"), b"x");
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o755)).unwrap();
        // Root ignores the mode: only check when the write was really refused.
        if let Err(e) = r {
            assert_eq!(e.kind, Kind::NotWritable);
        }
        assert_eq!(names(d.path()), Vec::<String>::new());
    }

    #[test]
    fn bad_base64_is_reported() {
        let a = Allowed::default();
        let err = save(&Cancel, &a, None, "a", "!!not base64").unwrap_err();
        assert_eq!(err.kind, Kind::BadData);
    }

    #[test]
    fn open_refuses_non_utf8_and_missing_files() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("b.mou.json");
        fs::write(&bin, [0xff, 0xfe, 0x00]).unwrap();
        let a = Allowed::default();
        assert_eq!(open_path(&a, &bin).unwrap_err().kind, Kind::NotUtf8);
        assert_eq!(
            open_path(&a, &d.path().join("none.mou.json"))
                .unwrap_err()
                .kind,
            Kind::Gone
        );
        assert_eq!(open_path(&a, d.path()).unwrap_err().kind, Kind::NotAProject);
    }

    #[test]
    fn a_dropped_file_can_be_saved_back() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("g.mou.json");
        fs::write(&f, "{}").unwrap();
        let a = Allowed::default();
        let o = open_path(&a, &f).unwrap();
        assert_eq!(o.content, "{}");
        save(&Cancel, &a, Some(&o.path), "g", &b64(b"{\"n\":1}")).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "{\"n\":1}");
    }

    #[cfg(feature = "smoke")]
    #[test]
    fn the_hook_exists_only_in_window_file_mode() {
        let dir = Some(std::ffi::OsString::from("/tmp/x"));
        assert!(Fixed::from_env(Some("window-file"), dir.clone()).is_some());
        assert!(Fixed::from_env(Some("window-file"), None).is_none());
        assert!(Fixed::from_env(Some("1"), dir.clone()).is_none());
        assert!(Fixed::from_env(None, dir).is_none());
    }

    #[test]
    fn fixed_save_never_takes_a_name_that_is_there() {
        let d = tempfile::tempdir().unwrap();
        let pick = Fixed(d.path().to_path_buf());
        let a = pick.save("p.mou.json").unwrap();
        fs::write(&a, "x").unwrap();
        let b = pick.save("p.mou.json").unwrap();
        assert_eq!(b.file_name().unwrap(), "p (2).mou.json");
        assert!(is_project(&b));
    }

    #[cfg(feature = "smoke")]
    #[test]
    fn fixed_open_takes_the_project_and_smoke_files_lists_all() {
        let d = tempfile::tempdir().unwrap();
        let pick = Fixed(d.path().to_path_buf());
        assert_eq!(pick.open(), None);
        let a = Allowed::default();
        save(&pick, &a, None, "gonna.mou.json", &b64(b"{}")).unwrap();
        save(&pick, &a, None, "gonna.pdf", &b64(b"%PDF-1.4")).unwrap();
        assert_eq!(pick.open(), Some(d.path().join("gonna.mou.json")));
        let l = smoke_files(d.path()).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[1].pdf && l[1].text.is_none());
        assert_eq!(l[0].text.as_deref(), Some("{}"));
    }

    #[test]
    fn a_file_changed_outside_is_not_rewritten() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c.mou.json");
        fs::write(&f, "one").unwrap();
        let a = Allowed::default();
        let o = open_path(&a, &f).unwrap();
        // Same bytes count, other content and time: the length alone would not tell.
        std::thread::sleep(Duration::from_millis(30));
        fs::write(&f, "two!").unwrap();
        let err = save(&Cancel, &a, Some(&o.path), "c", &b64(b"mine")).unwrap_err();
        assert_eq!(err.kind, Kind::Changed);
        assert_eq!(fs::read_to_string(&f).unwrap(), "two!");
        assert_eq!(names(d.path()), ["c.mou.json"]);
    }

    #[test]
    fn our_own_write_does_not_look_like_a_change() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c.mou.json");
        fs::write(&f, "one").unwrap();
        let a = Allowed::default();
        let o = open_path(&a, &f).unwrap();
        for text in ["two", "three"] {
            save(&Cancel, &a, Some(&o.path), "c", &b64(text.as_bytes())).unwrap();
        }
        assert_eq!(fs::read_to_string(&f).unwrap(), "three");
    }

    #[test]
    fn a_link_kept_across_a_restart_still_guards_the_file() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c.mou.json");
        fs::write(&f, "one").unwrap();
        let first = Allowed::default();
        let o = open_path(&first, &f).unwrap();
        let kept = stamp(&first, &o.path).expect("a stamp for a file the shell read");
        let kept: PageStamp = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();

        // Restart, the file untouched: the same file is rewritten.
        let second = Allowed::default();
        relink(&second, &o.path, &kept).unwrap();
        save(&Cancel, &second, Some(&o.path), "c", &b64(b"two")).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "two");

        // Restart, the file changed meanwhile: refused.
        let third = Allowed::default();
        relink(&third, &o.path, &kept).unwrap();
        let err = save(&Cancel, &third, Some(&o.path), "c", &b64(b"three")).unwrap_err();
        assert_eq!(err.kind, Kind::Changed);
        assert_eq!(fs::read_to_string(&f).unwrap(), "two");
    }

    #[test]
    fn relink_refuses_odd_paths_and_stamps() {
        let a = Allowed::default();
        let ok = PageStamp {
            modified: Some("1".into()),
            len: 1,
        };
        assert_eq!(
            relink(&a, "relative.mou.json", &ok).unwrap_err().kind,
            Kind::BadPath
        );
        assert_eq!(
            relink(&a, "/tmp/x.pdf", &ok).unwrap_err().kind,
            Kind::BadPath
        );
        let bad = PageStamp {
            modified: Some("soon".into()),
            len: 1,
        };
        assert_eq!(
            relink(&a, "/tmp/x.mou.json", &bad).unwrap_err().kind,
            Kind::BadPath
        );
        assert!(stamp(&a, "/tmp/never.mou.json").is_none());
    }

    #[test]
    fn a_path_allowed_but_never_read_is_not_rewritten() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c.mou.json");
        fs::write(&f, "one").unwrap();
        let a = Allowed::default();
        a.allow(&f);
        let err = save(&Cancel, &a, f.to_str(), "c", &b64(b"x")).unwrap_err();
        assert_eq!(err.kind, Kind::Changed);
    }

    #[test]
    fn stale_temporary_files_are_removed_and_recent_ones_kept() {
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join(".a.json.4242.tmp");
        let recent = d.path().join(".a.json.4343.tmp");
        let other = d.path().join(".b.json.4242.tmp");
        for p in [&old, &recent, &other] {
            fs::write(p, "x").unwrap();
        }
        let t = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(t)
            .unwrap();
        write_atomic(&d.path().join("a.json"), b"x").unwrap();
        assert_eq!(
            names(d.path()),
            [".a.json.4343.tmp", ".b.json.4242.tmp", "a.json"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link_and_the_real_file_is_written() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real.json");
        let link = d.path().join("link.json");
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("p.json");
        fs::write(&f, "old").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&f, b"new").unwrap();
        let mode = fs::metadata(&f).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    /// The page keeps its own list of the `kind`s and the command names (`fileLogic.ts`): same as here.
    #[test]
    fn the_page_knows_the_same_kinds_and_commands() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/ui/fileLogic.ts");
        let ts = fs::read_to_string(path).unwrap();
        let list = ts
            .split("SHELL_ERROR_KINDS = [")
            .nth(1)
            .and_then(|r| r.split("] as const").next())
            .expect("SHELL_ERROR_KINDS in fileLogic.ts");
        let mut page: Vec<String> = list
            .split('\'')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        let mut shell: Vec<String> = Kind::ALL
            .iter()
            .map(|k| {
                serde_json::to_value(k)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        page.sort();
        shell.sort();
        assert_eq!(
            page, shell,
            "fileLogic.ts SHELL_ERROR_KINDS vs files.rs Kind"
        );
        for cmd in ["file_save", "file_open", "file_stamp", "file_relink"] {
            assert!(
                ts.contains(&format!("'{cmd}'")),
                "{cmd} not called by fileLogic.ts"
            );
        }
    }

    #[test]
    fn project_names() {
        assert!(is_project(Path::new("/a/gonna.mou.json")));
        assert!(is_project(Path::new("/a/GONNA.MOU.JSON")));
        assert!(!is_project(Path::new("/a/gonna.json")));
        assert!(is_json(Path::new("/a/gonna.json")) && is_json(Path::new("/a/G.JSON")));
        assert!(!is_json(Path::new("/a/x.pdf")) && !is_json(Path::new("/a/noext")));
        assert!(!is_project(Path::new("/a/x.pdf")));
    }

    #[cfg(feature = "smoke")]
    #[test]
    fn smoke_files_read_the_pdf_whole_and_its_pages() {
        let d = tempfile::tempdir().unwrap();
        let pdf =
            b"%PDF-1.4\n<< /Type /Pages >>\n<< /Type /Page\n>>\n<< /Type /Page /X >>\n%%EOF\n";
        fs::write(d.path().join("a.pdf"), pdf).unwrap();
        fs::write(d.path().join("b.pdf"), &pdf[..30]).unwrap();
        let l = smoke_files(d.path()).unwrap();
        assert!(l[0].eof && l[0].pages == Some(2));
        assert!(!l[1].eof);
    }
}
