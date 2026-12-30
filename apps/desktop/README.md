# Moulage desktop (v1)

Tauri 2 shell around the web build in `apps/web`. It is outside the Cargo workspace, has its own
`Cargo.lock` and depends on no `mou-*` crate: the UI and the core run inside the webview.

Requires macOS 26 or later (WKWebView with WebGPU). Windows (WebView2) should work; Linux
(WebKitGTK) has no WebGPU, the app says that WebGPU is not available.

```
export PATH="$HOME/.cargo/bin:$PATH"
cd apps/desktop
cargo tauri build --no-bundle        # runs `npm --prefix ../web run build` first
cargo tauri dev                      # needs the Vite dev server (started by beforeDevCommand)
```

## File commands

The page reaches the disk only through four commands (permissions `allow-file-save`, `allow-file-open`,
`allow-file-stamp`, `allow-file-relink` in `capabilities/default.json`; the dialog plugin is registered but
has no permission for the page). The shell has no sentence of its own: the page says them, in its language.
Errors are `{ kind, name, detail }`: `kind` is one of `not_writable`, `changed`, `gone`, `bad_path`,
`not_a_project`, `too_large`, `not_utf8`, `bad_data`, `io`, `name` the file (empty where it says nothing),
`detail` the words of the system for `io`. The sentence of each kind is `shell.error` in
`apps/web/src/i18n/`. The words of the dialogs arrive with the call, as `labels: { title, filter }`.

- `file_save(path: string | null, name: string, bytes: string, labels) -> string | null`: `bytes` is base64
  (text and PDF alike). Without `path` the system "Save as" dialog opens (proposing `name`) and the
  chosen path is returned, `null` if cancelled. With `path` that file is rewritten; only paths the shell
  gave before (save, open, drop) are accepted, and the file must still exist (`gone` otherwise).
  Writing goes through a temporary file in the same folder and a rename.
- `file_open(labels) -> [path, content] | null`: system "Open" dialog; up to 64 MiB of UTF-8 text.
- `file_stamp(path)` and `file_relink(path, stamp)`: after a restart the page ties its work to the same file
  again, if nobody changed the file in the meantime (`changed` otherwise).
- Event `mou:open` on `window`: a `.mou.json` dropped on the window; `detail` is
  `{ path, content, error }` (`error` set, the other two null, if the file could not be read).
  The path may then be passed to `file_save`.

Opening by double click (file association) is not done: `.mou.json` has a double extension, which
the macOS document types cannot express without claiming every `.json` file.

`MOU_SMOKE=file MOU_SMOKE_DIR=<folder> mou-desktop` runs those commands with no window and no system
dialog: save as, reopen, save again on the same file, write a PDF; it exits 0 if the folder holds
exactly the two files. `check.mjs --only=desktop` runs it in a temporary folder.

`MOU_SMOKE=window-file MOU_SMOKE_DIR=<folder> mou-desktop` is the window version (criterion 4 of M5):
the real page opens the example, presses Save (one file, name in `file-current`), changes a size, Save
again (still one file, other content), New, Open (the garment is back) and downloads a PDF from Print, all
in the folder. The hook is in `files::Fixed::from_env`: only with that exact `MOU_SMOKE` value and a folder
the save and open commands skip the system dialogs; in the normal app they never do. Exit codes as the
smoke below (0 ok, 1 with the reason, 2 timeout, 3 window hidden); extra command `smoke_files` lists the folder.
`check.mjs --only=desktop` runs it after the first smoke.

## Smoke test

`MOU_SMOKE=1 src-tauri/target/release/mou-desktop` opens the window, waits for the app to publish
`mou:status` and exits: 0 on `ready` (after 30 presented frames, then the example `gonna-piega` opened, "On the body" turned on from its switch and the garment `still`, with no GPU error and no `console.error`), 1 on `unsupported`, `error` or "On the body" unavailable or in error (the message says which), 2 after 60 s without any result (the fall takes a few seconds),
3 if the window is hidden. It prints the status and `crossOriginIsolated`. The window must be
visible: with the display asleep or the screen locked the webview is `hidden`, `requestAnimationFrame`
does not run and the app never gets to `ready`; after 8 s the shell prints `smoke: window hidden` and
exits with 3. `node scripts/check.mjs --only=desktop` runs the smoke under `caffeinate` on macOS; with
`--strict` exit 3 is a failure (unlock the screen and rerun), without it a warning. The smoke commands
exist only when `MOU_SMOKE=1`; the smoke window is incognito (throwaway storage), so it neither reads nor changes the stored choices of the app ("On the body", the resumed project), and the script presses "On the body" only if it is off.

`src-tauri/app-icon.png` is a placeholder; regenerate icons with `cargo tauri icon src-tauri/app-icon.png`
(delete the `android` and `ios` folders it creates).
