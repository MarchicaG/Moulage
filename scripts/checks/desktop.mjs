import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { exists, readText, root } from '../lib/env.mjs';
import { skip } from '../lib/step.mjs';
import { hasTool, run, logged, tail } from '../lib/run.mjs';

/**
 * macOS only. `ioreg -n Root -d1` has the root key `IOConsoleLocked`, `Yes` while the screen is
 * locked (checked unlocked: `No`); `CGSSessionScreenIsLocked` appears in the console session
 * dictionary of some versions. Either means locked. Returns `{ locked, unknown }`: `unknown` when
 * `ioreg` fails or neither key is in the output (then "unlocked" would be an assumption).
 */
function screenState() {
  if (process.platform !== 'darwin') return { locked: false, unknown: false };
  const r = run('ioreg', ['-n', 'Root', '-d1']);
  if (!r.ok) return { locked: false, unknown: true };
  const m = /"(?:IOConsoleLocked|CGSSessionScreenIsLocked)"\s*=\s*(Yes|No|1|0)/.exec(r.out);
  if (!m) return { locked: false, unknown: true };
  return { locked: /^(Yes|1)$/.test(m[1]), unknown: false };
}

/** `MOU_SMOKE=file`: save, reopen, save again on the same file, PDF, in a temporary folder. */
function runFileSmoke(ctx, cwd) {
  const manifest = readText('apps', 'desktop', 'src-tauri', 'Cargo.toml');
  const name = /\[package\][^[]*?name\s*=\s*"([^"]+)"/s.exec(manifest)?.[1];
  const exe = path.join(cwd, 'src-tauri', 'target', 'release', name + (process.platform === 'win32' ? '.exe' : ''));
  if (!fs.existsSync(exe)) return ctx.fail(`built binary not found: ${exe}`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mou-smoke-file-'));
  try {
    const res = logged(ctx.name, run(exe, [], { env: { MOU_SMOKE: 'file', MOU_SMOKE_DIR: dir }, timeout: 30_000 }));
    if (!res.ok) ctx.fail(`${res.shown} (exit ${res.code})\n${tail(res.out)}`);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs one window smoke; false if the window was hidden (the next one would be too). */
function windowSmoke(ctx, exe, mode) {
  // caffeinate keeps the screen awake: a hidden WKWebView page never reaches `ready`.
  const cafe = process.platform === 'darwin' && hasTool('caffeinate', ['-h']);
  const [cmd, args] = cafe ? ['caffeinate', ['-dimsu', exe]] : [exe, []];
  const env = { MOU_SMOKE: mode };
  let dir = null;
  if (mode === 'window-file') {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mou-smoke-window-'));
    env.MOU_SMOKE_DIR = dir;
  }
  try {
    const res = logged(ctx.name, run(cmd, args, { env, timeout: 90_000 }));
    if (res.ok) return true;
    if (res.code === 3 && /smoke: window hidden/.test(res.out)) {
      // Exit 3 is the shell's dedicated "page hidden" code (main.rs).
      // Under --strict the smoke is the only check of the Tauri webview: not running it is a failure.
      if (ctx.opts.strict) {
        ctx.fail(`smoke ${mode} not run: window hidden; sblocca lo schermo e rilancia \`node scripts/check.mjs --only=desktop\``);
      } else {
        ctx.warn(`smoke ${mode} not run: window hidden`);
        ctx.note(`smoke ${mode} not run: window hidden`);
      }
      return false;
    }
    ctx.fail(`smoke ${mode}: ${res.shown} (exit ${res.code})\n${tail(res.out)}`);
    return true;
  } finally {
    if (dir) fs.rmSync(dir, { recursive: true, force: true });
  }
}

export default function desktop(ctx) {
  if (!exists('apps', 'desktop', 'src-tauri', 'Cargo.toml')) return skip('apps/desktop not present yet (T14)');
  // `cargo` exists whenever this runs: probe the subcommand itself (exit code), not the binary.
  if (!run('cargo', ['tauri', '--version']).ok) return skip('cargo-tauri not installed');
  const cwd = path.join(root, 'apps', 'desktop');
  // The smoke hooks exist only in a build with the cargo feature `smoke` (and its capability, merged
  // by `--config`): the product build has none. This binary is for the smokes below, not to ship.
  const smokeConf = path.join(cwd, 'src-tauri', 'tauri.smoke.conf.json');
  if (!ctx.sh('cargo', ['tauri', 'build', '--no-bundle', '--features', 'smoke', '--config', smokeConf], { cwd }).ok) return ctx.result();
  // The file smoke has no window: it runs even with the screen locked and in --ci.
  runFileSmoke(ctx, cwd);
  if (ctx.opts.ci) {
    ctx.note('window smoke not run in --ci');
    return ctx.result();
  }
  const screen = screenState();
  if (screen.unknown) {
    ctx.warn('cannot tell whether the screen is locked (ioreg failed or neither IOConsoleLocked nor CGSSessionScreenIsLocked found): running the smoke anyway');
  }
  if (screen.locked) {
    // A locked screen hides the webview: the smoke would only time out. Say so before running it.
    const msg = 'smoke not run: screen locked; sblocca lo schermo e rilancia `node scripts/check.mjs --only=desktop`';
    if (ctx.opts.strict) return ctx.fail(msg), ctx.result();
    ctx.warn(msg);
    ctx.note(msg);
    return ctx.result();
  }
  const manifest = readText('apps', 'desktop', 'src-tauri', 'Cargo.toml');
  const name = /\[\[bin\]\][^[]*?name\s*=\s*"([^"]+)"/s.exec(manifest)?.[1]
    ?? /\[package\][^[]*?name\s*=\s*"([^"]+)"/s.exec(manifest)?.[1];
  const exe = path.join(cwd, 'src-tauri', 'target', 'release', name + (process.platform === 'win32' ? '.exe' : ''));
  if (!fs.existsSync(exe)) {
    ctx.fail(`built binary not found: ${exe}`);
  } else {
    // The window smokes: the app (`1`) and Save / Open / PDF in the real page (`window-file`).
    for (const mode of ['1', 'window-file']) {
      if (!windowSmoke(ctx, exe, mode)) break;
    }
  }
  return ctx.result();
}
