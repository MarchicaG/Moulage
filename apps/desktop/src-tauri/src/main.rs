//! Tauri shell around the web build. It holds no logic of its own: the UI and the core
//! run inside the webview. With `MOU_SMOKE=1` it acts as a smoke test (see `README.md`).

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod files;

use files::{Allowed, FileError, Opened, Picker};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
#[cfg(feature = "smoke")]
use std::time::Duration;
use tauri::webview::DownloadEvent;
use tauri::{AppHandle, DragDropEvent, Manager, State, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

#[cfg(feature = "smoke")]
/// Injected before the page scripts run. Waits for a final `mou:status` and reports it. On `ready`
/// it turns the timing overlay on, waits for 30 presented frames, then opens the example
/// `gonna-piega`, turns "Addosso" on and waits for the state `still`; it fails on a GPU error, a
/// `console.error` or `unavailable`, and reports `hidden` if the page is hidden meanwhile.
/// `__MOU_SMOKE__` makes the web app expose the two counters (`window.__mouCounters`, see
/// `wasmClient.ts`): nothing of the app is exposed without `MOU_SMOKE=1`.
const SMOKE_SCRIPT: &str = r#"
(() => {
  window.__MOU_SMOKE__ = true;
  const consoleErrors = [];
  let settling = false;
  const settle = () => {
    if (settling) return;
    settling = true;
    // The core draws only when something changed, so a still scene would stay at one frame.
    // Turning the timing overlay on once (the real path UI -> bus -> core) makes it redraw on
    // every frame, and also exercises the GPU timestamp queries in this webview.
    const toggle = document.querySelector('[data-testid=perf-toggle]');
    if (!toggle) return report('error', 'perf-toggle missing');
    toggle.click();
    const poll = () => {
      if (document.visibilityState === 'hidden') return report('hidden', 'page became hidden before 30 frames');
      const c = window.__mouCounters && window.__mouCounters();
      if (!c) return report('error', 'smoke counters missing');
      if (consoleErrors.length > 0) return report('error', `console.error: ${consoleErrors[0]}`);
      if (c.gpuErrors > 0) return report('error', `${c.gpuErrors} uncaptured GPU error(s)`);
      if (c.rendered >= 30) return wear(c.rendered);
      setTimeout(poll, 50);
    };
    poll();
  };
  // Second part: the dress on the body. Opens the example `gonna` (gonna-piega) from the menu,
  // turns "Addosso" on from the real switch and waits for the garment to be still (the card
  // carries it in `data-state`). It runs the ten compute shaders of the simulation in this webview.
  const wear = (rendered) => {
    const byId = (id) => document.querySelector(`[data-testid=${id}]`);
    const state = () => { const card = byId('worn-card'); return card ? card.dataset.state : 'none'; };
    const fail = (why) => report('error', why);
    const menu = byId('examples');
    if (!menu) return fail('Addosso: the examples menu is missing');
    menu.click();
    let tries = 0;
    const open = () => {
      const item = byId('examples-gonna');
      if (!item) return ++tries < 40 ? setTimeout(open, 50) : fail('Addosso: example gonna-piega not in the menu');
      item.click();
      waitSwitch();
    };
    let clicked = false;
    let started = 0;
    const waitSwitch = () => {
      if (document.visibilityState === 'hidden') return report('hidden', 'page became hidden before the dress fell');
      if (consoleErrors.length > 0) return report('error', `console.error: ${consoleErrors[0]}`);
      const c = window.__mouCounters();
      if (c.gpuErrors > 0) return report('error', `${c.gpuErrors} uncaptured GPU error(s) while the dress fell`);
      const sw = byId('worn-switch');
      if (!clicked) {
        if (!sw) return setTimeout(waitSwitch, 50);
        clicked = true;
        // Idempotent: a switch already on (restored from the stored choice) is left alone.
        if (sw.getAttribute('aria-checked') !== 'true') sw.click();
        started = Date.now();
        return setTimeout(waitSwitch, 50);
      }
      const st = state();
      if (st === 'off' && Date.now() - started > 5000) return fail('Addosso did not start within 5 s of turning it on');
      const note = byId('worn-note');
      if (st === 'unavailable') return fail(`Addosso is not available in this webview: ${note ? note.innerText : 'no reason given'}`);
      if (st === 'still') return report('ready', `rendered=${c.rendered} worn=still (gonna-piega fell and rested)`);
      setTimeout(waitSwitch, 100);
    };
    setTimeout(open, 100);
  };
  const report = (status, message) => {
    window.__TAURI_INTERNALS__.invoke('smoke_report', {
      status,
      message: String(message || ''),
      isolated: window.crossOriginIsolated === true,
    });
  };
  const check = () => {
    const s = document.documentElement.dataset.mouStatus;
    if (s === 'ready') settle();
    else if (s === 'unsupported' || s === 'error') report(s, '');
  };
  window.addEventListener('mou:status', (e) => {
    const d = e.detail || {};
    if (d.status === 'ready') settle();
    else if (d.status === 'unsupported' || d.status === 'error') report(d.status, d.message);
  });
  window.addEventListener('DOMContentLoaded', check);
  // Progress line after 5 s, to tell "stuck" from "never loaded" when the smoke times out.
  setTimeout(() => {
    window.__TAURI_INTERNALS__.invoke('smoke_log', {
      line: `status=${document.documentElement.dataset.mouStatus} gpu=${'gpu' in navigator} ` +
        `isolated=${window.crossOriginIsolated} secure=${window.isSecureContext} href=${location.href}`,
    });
  }, 5000);
  let frames = 0;
  const count = () => { frames += 1; requestAnimationFrame(count); };
  requestAnimationFrame(count);
  // A hidden page (screen off or locked) never runs requestAnimationFrame: the app cannot
  // reach `ready`. Report it apart from a real failure.
  setTimeout(() => {
    if (document.visibilityState === 'hidden' && document.documentElement.dataset.mouStatus !== 'ready') {
      report('hidden', 'page visibility is hidden');
    }
  }, 8000);
  setTimeout(async () => {
    const log = (line) => window.__TAURI_INTERNALS__.invoke('smoke_log', { line });
    log(`raf frames=${frames} visibility=${document.visibilityState}`);
    try {
      const a = await Promise.race([navigator.gpu.requestAdapter(), new Promise((r) => setTimeout(() => r('timeout'), 3000))]);
      log(`adapter=${a === 'timeout' ? 'timeout' : a ? 'ok' : 'null'}`);
    } catch (e) { log(`adapter error ${e}`); }
  }, 6000);
  window.addEventListener('unhandledrejection', (e) => {
    window.__TAURI_INTERNALS__.invoke('smoke_log', { line: `rejection: ${e.reason}` });
  });
  window.addEventListener('securitypolicyviolation', (e) => {
    window.__TAURI_INTERNALS__.invoke('smoke_log', { line: `csp: ${e.violatedDirective} ${e.blockedURI}` });
  });
  for (const level of ['error', 'warn']) {
    const orig = console[level].bind(console);
    console[level] = (...a) => {
      window.__TAURI_INTERNALS__.invoke('smoke_log', { line: `console.${level}: ${a.join(' ')}` });
      if (level === 'error') consoleErrors.push(a.join(' '));
      orig(...a);
    };
  }
  window.addEventListener('error', (e) => {
    window.__TAURI_INTERNALS__.invoke('smoke_log', { line: `error: ${e.message}` });
  });
})();
"#;

#[cfg(feature = "smoke")]
/// Injected with `MOU_SMOKE=window-file`: drives the real page through Save, Save again, New,
/// Open, an example then Save (a new file) and the PDF, in the folder `MOU_SMOKE_DIR` (the shell uses it instead of the system
/// dialogs, see `smoke_picker`), and checks the folder through `smoke_files`.
const FILE_SMOKE_SCRIPT: &str = r#"
(() => {
  const inv = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args || {});
  const report = (status, message) => inv('smoke_report', { status, message: String(message || ''), isolated: window.crossOriginIsolated === true });
  class Fail extends Error {}
  class Hidden extends Error {}
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const byId = (id) => document.querySelector(`[data-testid=${id}]`);
  const waitFor = async (what, fn, ms = 15000) => {
    const t0 = Date.now();
    for (;;) {
      if (document.visibilityState === 'hidden') throw new Hidden(`page hidden while waiting for ${what}`);
      const v = await fn();
      if (v) return v;
      if (Date.now() - t0 > ms) throw new Fail(`timeout waiting for ${what}`);
      await sleep(50);
    }
  };
  const click = async (id) => {
    const el = await waitFor(`button ${id}`, () => byId(id));
    await waitFor(`button ${id} enabled`, () => !el.disabled);
    el.click();
  };
  const files = () => inv('smoke_files');
  const status = () => new Promise((resolve) => {
    const done = (d) => d && ['ready', 'unsupported', 'error'].includes(d.status);
    const s = document.documentElement.dataset.mouStatus;
    if (done({ status: s })) return resolve({ status: s });
    window.addEventListener('mou:status', (e) => { if (done(e.detail)) resolve(e.detail); });
  });
  const log = (line) => inv('smoke_log', { line });
  const run = async () => {
    log('waiting for the app');
    const st = await status();
    log(`app ${st.status}`);
    if (st.status !== 'ready') throw new Fail(`app status ${st.status} ${st.message || ''}`);
    await click('examples');
    log('menu open');
    await click('examples-gonna');
    log('example clicked');
    await waitFor('the example open', () => !byId('file-new').disabled);
    // 1. Save: one file, its name in the bar.
    await click('file-save');
    const cur = await waitFor('the file name in the bar (file-current)', () => byId('file-current'));
    let list = await files();
    if (list.length !== 1 || !list[0].name.endsWith('.mou.json')) throw new Fail(`after Save the folder holds ${JSON.stringify(list.map((f) => f.name))}, expected one .mou.json`);
    const name = list[0].name;
    const first = list[0].text;
    if (cur.textContent !== name) throw new Fail(`bar shows "${cur.textContent}", file is "${name}"`);
    // 2. Change a size, Save again: same single file, other content.
    const chip = await waitFor('a size chip not pressed', () => [...document.querySelectorAll('[data-testid^=size-]')].find((c) => c.getAttribute('aria-pressed') === 'false'));
    chip.click();
    await waitFor('the size chip pressed', () => chip.getAttribute('aria-pressed') === 'true');
    await click('file-save');
    list = await waitFor('the file rewritten', async () => {
      const l = await files();
      return l.length === 1 && l[0].text !== first ? l : null;
    }).catch(async (e) => { if (e instanceof Hidden) throw e; throw new Fail(`${e.message}: folder ${JSON.stringify((await files()).map((f) => f.name))}`); });
    if (list[0].name !== name) throw new Fail(`second Save wrote "${list[0].name}", not "${name}"`);
    // 3. New, then Open: the saved garment comes back (file in the bar, the size pressed).
    await click('file-new');
    await waitFor('the bar cleared after New', () => !byId('file-current'));
    await click('file-open');
    const back = await waitFor('the file name back in the bar after Open', () => byId('file-current'));
    if (back.textContent !== name) throw new Fail(`after Open the bar shows "${back.textContent}"`);
    const sizeId = chip.dataset.testid;
    await waitFor('the changed size pressed again after Open', () => byId(sizeId) && byId(sizeId).getAttribute('aria-pressed') === 'true');
    // 3b. An example over the reopened work unties the file: Save writes a new one, the first stays as it was.
    const before = (await files()).find((f) => f.name === name).text;
    await click('examples');
    await click('examples-corpetto'); // another garment: the same one would be no step of the history, and no new document
    await waitFor('the bar cleared after the example', () => !byId('file-current'));
    await click('file-save');
    list = await waitFor('a second project file', async () => {
      const l = await files();
      return l.filter((f) => f.name.endsWith('.mou.json')).length === 2 ? l : null;
    }).catch(async (e) => { if (e instanceof Hidden) throw e; throw new Fail(`${e.message}: folder ${JSON.stringify((await files()).map((f) => f.name))}`); });
    if (list.find((f) => f.name === name).text !== before) throw new Fail(`the example was saved over "${name}"`);
    // 4. PDF from Print, in the same folder.
    await click('mode-pattern');
    await click('print-open');
    // What the bar says while it works: the sheets before, "PDF pronto: N pagine" after.
    const said = [];
    const seen = new MutationObserver(() => {
      const m = byId('print-message');
      if (m && said[said.length - 1] !== m.textContent) said.push(m.textContent);
    });
    seen.observe(document.body, { childList: true, subtree: true, characterData: true });
    await click('print-download');
    // With warnings the first tap only asks: confirm once.
    await sleep(300);
    const dl = byId('print-download');
    if (dl && dl.dataset.armed === 'true') dl.click();
    list = await waitFor('the PDF in the folder', async () => {
      const l = await files();
      return l.some((f) => f.pdf) ? l : null;
    });
    if (list.length !== 3 || list.filter((f) => f.name.endsWith('.mou.json')).length !== 2) throw new Fail(`final folder: ${JSON.stringify(list.map((f) => f.name))}`);
    // The file itself: whole, with the pages the app announced, a plausible size, the name from the garment.
    const pdf = list.find((f) => f.pdf);
    seen.disconnect();
    if (!pdf.eof) throw new Fail(`the PDF ${pdf.name} does not end with %%EOF`);
    if (!/-a4\.pdf$/.test(pdf.name)) throw new Fail(`the PDF is named "${pdf.name}", expected the garment and -a4`);
    if (pdf.len < 5000 || pdf.len > 50 * 1024 * 1024) throw new Fail(`the PDF is ${pdf.len} bytes: not plausible`);
    const announced = said.map((t) => /PDF pronto: (\d+) pagin/.exec(t)).find(Boolean);
    if (announced) {
      if (Number(announced[1]) !== pdf.pages) throw new Fail(`the app announced ${announced[1]} pages, the file has ${pdf.pages}`);
    } else if (!said.some((t) => /PDF scaricato|avvis/.test(t))) {
      throw new Fail(`the bar never said the PDF was ready: ${JSON.stringify(said)}`);
    }
    if (!(pdf.pages >= 1)) throw new Fail(`the PDF has ${pdf.pages} pages`);
    await waitFor('the bar says where the PDF was saved', () => /Salvato in /.test(byId('print-message')?.textContent || ''));
    return `saved ${name} twice (one file), reopened, an example saved to a new file and left ${name} intact, pdf ${pdf.name} (${pdf.len} bytes, ${pdf.pages} pages, announced ${announced ? announced[1] : 'with warnings'})`;
  };
  // The checks below read Italian sentences (the storage of the smoke is a throwaway one).
  localStorage.setItem('moulage.lang.v1', 'it');
  window.addEventListener('DOMContentLoaded', () => {
    run().then(
      (msg) => report('ready', msg),
      (e) => report(e instanceof Hidden ? 'hidden' : 'error', e && e.message ? e.message : e),
    );
  });
  setTimeout(() => {
    if (document.visibilityState === 'hidden' && document.documentElement.dataset.mouStatus !== 'ready') report('hidden', 'page visibility is hidden');
  }, 8000);
  window.addEventListener('unhandledrejection', (e) => inv('smoke_log', { line: `rejection: ${e.reason}` }));
  window.addEventListener('error', (e) => inv('smoke_log', { line: `error: ${e.message}` }));
  setTimeout(() => inv('smoke_log', { line: `status=${document.documentElement.dataset.mouStatus} visibility=${document.visibilityState}` }), 5000);
})();
"#;

#[cfg(feature = "smoke")]
/// Exit code for a smoke status: 0 on `ready`, 3 on `hidden` (window not visible, an
/// environment limit rather than an app defect), 1 on `unsupported` or `error`.
/// The 60 s timeout exits with 2.
fn exit_code(status: &str) -> i32 {
    match status {
        "ready" => 0,
        "hidden" => 3,
        _ => 1,
    }
}

/// `dir/name`, or `dir/stem (2).ext`, `(3)`, ... if a file of that name already exists there:
/// a download never overwrites what the user has.
fn free_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    // Only the file name counts: the page cannot make the file land outside the folder.
    let name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("download");
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path.extension().and_then(|e| e.to_str());
    (2..10_000)
        .map(|n| match ext {
            Some(ext) => dir.join(format!("{stem} ({n}).{ext}")),
            None => dir.join(format!("{stem} ({n})")),
        })
        .find(|p| !exists(p))
        .unwrap_or(first)
}

/// A JavaScript string literal for `text`.
fn js_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(feature = "smoke")]
/// Window-file smoke only: what the smoke folder holds now.
#[tauri::command]
fn smoke_files() -> Result<Vec<files::SmokeFile>, String> {
    let dir = std::env::var_os("MOU_SMOKE_DIR").ok_or("MOU_SMOKE_DIR is not set")?;
    files::smoke_files(Path::new(&dir))
}

#[cfg(feature = "smoke")]
#[tauri::command]
fn smoke_log(line: &str) {
    println!("smoke: {line}");
}

// Tauri injects `AppHandle` by value; it cannot be taken by reference.
#[cfg(feature = "smoke")]
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
fn smoke_report(app: AppHandle, status: &str, message: &str, isolated: bool) {
    if status == "hidden" {
        println!("smoke: window hidden");
    }
    println!("smoke: status={status} crossOriginIsolated={isolated} message={message:?}");
    app.exit(exit_code(status));
}

/// What the shell tells the page about a file dropped on the window: the event `mou:open`
/// (`CustomEvent`, `detail` of this shape).
/// Either `path` and `content`, or `error`.
#[derive(Debug, Clone, Serialize)]
struct OpenEvent {
    path: Option<String>,
    content: Option<String>,
    error: Option<FileError>,
}

impl From<Result<Opened, FileError>> for OpenEvent {
    fn from(r: Result<Opened, FileError>) -> Self {
        match r {
            Ok(o) => Self {
                path: Some(o.path),
                content: Some(o.content),
                error: None,
            },
            Err(e) => Self {
                path: None,
                content: None,
                error: Some(e),
            },
        }
    }
}

/// State of the file commands: the paths the page may write to.
#[derive(Default)]
struct Shell {
    allowed: Allowed,
}

/// The words of a system dialog, in the language of the page (`dialogLabels` in `shellText.ts`).
#[derive(Debug, Clone, Default, Deserialize)]
struct DialogLabels {
    title: String,
    /// The kind of file.
    filter: String,
}

/// The system dialogs, with the words of the page. Without them the dialog has the title of the
/// system and a filter that is the name of the program: the shell has no sentence of its own.
struct Dialogs {
    app: AppHandle,
    labels: Option<DialogLabels>,
}

impl Dialogs {
    /// A dialog for files of the given extension.
    fn file(&self, extension: &str) -> FileDialogBuilder<tauri::Wry> {
        let dialog = self.app.dialog().file();
        match &self.labels {
            Some(l) => dialog
                .set_title(&l.title)
                .add_filter(&l.filter, &[extension]),
            None => dialog.add_filter("Moulage", &[extension]),
        }
    }
}

#[cfg(feature = "smoke")]
/// The smoke hook (`MOU_SMOKE=window-file` + `MOU_SMOKE_DIR`): no system dialog. `None` always in
/// the normal app, where `MOU_SMOKE` is not set.
fn smoke_picker() -> Option<files::Fixed> {
    files::Fixed::from_env(
        std::env::var("MOU_SMOKE").ok().as_deref(),
        std::env::var_os("MOU_SMOKE_DIR"),
    )
}

impl Picker for Dialogs {
    fn save(&self, name: &str) -> Option<PathBuf> {
        #[cfg(feature = "smoke")]
        if let Some(fixed) = smoke_picker() {
            return fixed.save(name);
        }
        let extension = match Path::new(name).extension().and_then(|e| e.to_str()) {
            Some("pdf") => "pdf",
            _ => "json",
        };
        self.file(extension)
            .set_file_name(name)
            .blocking_save_file()?
            .into_path()
            .ok()
    }

    fn open(&self) -> Option<PathBuf> {
        #[cfg(feature = "smoke")]
        if let Some(fixed) = smoke_picker() {
            return fixed.open();
        }
        self.file("json").blocking_pick_file()?.into_path().ok()
    }
}

/// Without `path`: the system "Save as" dialog; returns the chosen path, `None` if cancelled.
/// With `path` (one the shell gave before): rewrites that file. `bytes` is base64,
/// `labels` the words of the dialog.
// Tauri hands `State` and `AppHandle` by value.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
async fn file_save(
    app: AppHandle,
    shell: State<'_, Shell>,
    path: Option<String>,
    name: String,
    bytes: String,
    labels: Option<DialogLabels>,
) -> Result<Option<String>, FileError> {
    files::save(
        &Dialogs { app, labels },
        &shell.allowed,
        path.as_deref(),
        &name,
        &bytes,
    )
}

/// The system "Open" dialog: `(path, content)`, `None` if cancelled.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
async fn file_open(
    app: AppHandle,
    shell: State<'_, Shell>,
    labels: Option<DialogLabels>,
) -> Result<Option<(String, String)>, FileError> {
    Ok(files::open(&Dialogs { app, labels }, &shell.allowed)?.map(|o| (o.path, o.content)))
}

/// What the shell last saw of a file it gave (path of a save, an open or a drop): the page keeps it
/// to tie the work to the file again after a restart.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
async fn file_stamp(
    shell: State<'_, Shell>,
    path: String,
) -> Result<Option<files::PageStamp>, FileError> {
    Ok(files::stamp(&shell.allowed, &path))
}

/// After a restart: allows again the file the work was tied to, with the stamp of `file_stamp`.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
async fn file_relink(
    shell: State<'_, Shell>,
    path: String,
    stamp: files::PageStamp,
) -> Result<(), FileError> {
    files::relink(&shell.allowed, &path, &stamp)
}

/// Reads a dropped project file and tells the page with the event `mou:open`.
fn deliver(app: &AppHandle, path: &Path) {
    let shell = app.state::<Shell>();
    let event: OpenEvent = if files::is_json(path) {
        files::open_path(&shell.allowed, path).into()
    } else {
        Err(files::not_a_project()).into()
    };
    if let Some(window) = app.get_webview_window("main")
        && let Ok(json) = serde_json::to_string(&event)
    {
        let _ = window.eval(format!(
            "window.dispatchEvent(new CustomEvent('mou:open', {{ detail: {json} }}));"
        ));
    }
}

// Setup of the window and the command lists of each smoke mode: one place, in order.
#[allow(clippy::too_many_lines)]
fn main() {
    #[cfg(feature = "smoke")]
    let mode = std::env::var("MOU_SMOKE").unwrap_or_default();
    #[cfg(feature = "smoke")]
    if mode == "file" {
        std::process::exit(file_smoke());
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shell::default())
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                // A project first, then any `.json` (the core refuses what is not one); anything else is told.
                let pick = paths
                    .iter()
                    .find(|p| files::is_project(p))
                    .or_else(|| paths.iter().find(|p| files::is_json(p)))
                    .or_else(|| paths.first());
                if let Some(path) = pick {
                    deliver(window.app_handle(), path);
                }
            }
        });
    // Without the `smoke` feature the smoke commands do not exist: a script in the webview cannot
    // close the app. With it, they exist only for the matching `MOU_SMOKE` mode.
    #[cfg(feature = "smoke")]
    let builder = if mode == "window-file" {
        builder.invoke_handler(tauri::generate_handler![
            smoke_report,
            smoke_log,
            smoke_files,
            file_save,
            file_open,
            file_stamp,
            file_relink
        ])
    } else if mode == "1" {
        builder.invoke_handler(tauri::generate_handler![smoke_report, smoke_log])
    } else {
        builder.invoke_handler(tauri::generate_handler![
            file_save,
            file_open,
            file_stamp,
            file_relink
        ])
    };
    #[cfg(not(feature = "smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        file_save,
        file_open,
        file_stamp,
        file_relink
    ]);
    let app = builder
        .setup(move |app| {
            // The window is declared in `tauri.conf.json` with `create: false`, so the
            // smoke script can be attached before the page loads.
            let config = app.config().app.windows[0].clone();
            let mut window = WebviewWindowBuilder::from_config(app, &config)?;
            #[cfg(feature = "smoke")]
            if mode == "1" || mode == "window-file" {
                // Incognito: the page's storage is a throwaway one, so the smoke neither reads
                // the user's stored choices (Addosso, resumed project) nor writes its own.
                let script = if mode == "window-file" {
                    FILE_SMOKE_SCRIPT
                } else {
                    SMOKE_SCRIPT
                };
                window = window.initialization_script(script).incognito(true);
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(60));
                    println!("smoke: timeout after 60 s");
                    handle.exit(2);
                });
            }
            // The PDF of the print comes as a download of the page: it is saved in the Downloads
            // folder of the user, and the page is told where (`mou:saved`).
            let saving: Arc<Mutex<Option<PathBuf>>> = Arc::default();
            window = window.on_download(move |webview, event| match event {
                DownloadEvent::Requested { destination, .. } => {
                    let name = destination
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("download")
                        .to_owned();
                    let Ok(dir) = webview.path().download_dir() else {
                        return false;
                    };
                    let target = free_path(&dir, &name, Path::exists);
                    if let Ok(mut slot) = saving.lock() {
                        *slot = Some(target.clone());
                    }
                    *destination = target;
                    true
                }
                DownloadEvent::Finished { path, success, .. } => {
                    // macOS gives no path at the end: the one chosen at the start is used.
                    let chosen = saving.lock().ok().and_then(|mut slot| slot.take());
                    if success && let Some(path) = path.or(chosen) {
                        let script = format!(
                            "window.dispatchEvent(new CustomEvent('mou:saved', {{ detail: {} }}));",
                            js_string(&path.to_string_lossy())
                        );
                        let _ = webview.eval(script);
                    }
                    true
                }
                _ => true,
            });
            let window = window.build()?;
            println!("smoke: visible={:?}", window.is_visible());
            window.show()?;
            window.set_focus()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the Moulage desktop shell");
    app.run(|_, _| {});
}

#[cfg(feature = "smoke")]
/// `MOU_SMOKE=file`: the file commands without window nor system dialog, in the folder
/// `MOU_SMOKE_DIR`. Exit 0 on success, 1 on failure.
fn file_smoke() -> i32 {
    let Some(dir) = std::env::var_os("MOU_SMOKE_DIR").map(PathBuf::from) else {
        println!("smoke: MOU_SMOKE_DIR is not set");
        return 1;
    };
    match files::smoke(&dir) {
        Ok(msg) => {
            println!("smoke: file ok: {msg}");
            0
        }
        Err(e) => {
            println!("smoke: file failed: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_path_keeps_a_free_name() {
        let dir = Path::new("/d");
        assert_eq!(
            free_path(dir, "corpetto-44-a4.pdf", |_| false),
            dir.join("corpetto-44-a4.pdf")
        );
    }

    #[test]
    fn free_path_adds_a_number_before_the_extension() {
        let dir = Path::new("/d");
        let taken = [dir.join("a.pdf"), dir.join("a (2).pdf")];
        assert_eq!(
            free_path(dir, "a.pdf", |p| taken.iter().any(|t| t == p)),
            dir.join("a (3).pdf")
        );
        assert_eq!(
            free_path(dir, "a.pdf", |p| p == dir.join("a.pdf")),
            dir.join("a (2).pdf")
        );
    }

    #[test]
    fn free_path_stays_in_the_folder() {
        let dir = Path::new("/d");
        assert_eq!(
            free_path(dir, "../../etc/x.pdf", |_| false),
            dir.join("x.pdf")
        );
    }

    #[test]
    fn js_string_escapes() {
        assert_eq!(js_string("a\\b\"c"), "\"a\\\\b\\\"c\"");
    }
}
