// Repository policy: crate layering (D1), unsafe policy, wasm-bindgen pin, licenses.
import fs from 'node:fs';
import path from 'node:path';
import { root, exists, readText } from '../lib/env.mjs';
import { run, logged } from '../lib/run.mjs';
import { classify } from '../lib/licenses.mjs';

const ORDER = ['mou-math', 'mou-mesh', 'mou-geodesic', 'mou-pattern', 'mou-sim', 'mou-render', 'mou-io', 'mou-core', 'mou-wasm'];
const UNSAFE_ALLOWED = new Set(['mou-render', 'mou-sim']);
// Workspace members outside D1 that sit above everything (benches/ is the package mou-benches).
const EXTRA_MEMBERS = new Set(['mou-benches']);
// Pairs that must never depend on each other: they meet only in mou-core (D4).
const FORBIDDEN_PAIRS = [['mou-render', 'mou-sim']];

const desktopManifest = path.join('apps', 'desktop', 'src-tauri', 'Cargo.toml');

function metadata(ctx, manifest) {
  const args = ['metadata', '--format-version', '1', '--locked'];
  if (manifest) args.push('--manifest-path', manifest);
  const r = run('cargo', args);
  // The JSON is huge: the log gets a summary on success, the full output on failure.
  const meta = r.ok ? JSON.parse(r.stdout) : null;
  logged(ctx.name, { ...r, out: meta ? `${meta.packages.length} packages` : r.out });
  if (!meta) ctx.fail(`cargo metadata ${manifest ?? ''} failed:\n${r.out.slice(-1500)}`);
  return meta;
}

/** Layering errors for workspace packages ({ name, dependencies: [{ name, kind }] }). Pure. */
export function layeringErrors(packages) {
  const errors = [];
  for (const p of packages) {
    if (EXTRA_MEMBERS.has(p.name)) continue;
    if (!p.name.startsWith('mou-')) {
      errors.push(`layering: workspace member ${p.name} does not start with "mou-": the layering and unsafe checks would skip it (rename it, or add it to EXTRA_MEMBERS in scripts/checks/policy.mjs)`);
      continue;
    }
    const rank = ORDER.indexOf(p.name);
    if (rank < 0) {
      errors.push(`layering: ${p.name} is not in the crate order of D1 (add it to ORDER in scripts/checks/policy.mjs after deciding where it sits)`);
      continue;
    }
    for (const d of p.dependencies.filter((x) => x.name.startsWith('mou-'))) {
      // A dev-dependency on itself (to enable test-only features) is allowed; nothing else is.
      if (d.name === p.name && d.kind === 'dev') continue;
      const r = ORDER.indexOf(d.name);
      if (r < 0 || r >= rank) errors.push(`layering: ${p.name} depends on ${d.name} (dependencies must point downward)`);
      if (FORBIDDEN_PAIRS.some(([a, b]) => (p.name === a && d.name === b) || (p.name === b && d.name === a))) {
        errors.push(`layering: ${p.name} depends on ${d.name} (render and sim meet only in mou-core, D4)`);
      }
    }
  }
  return errors;
}

function checkLayering(ctx, meta) {
  const members = new Set(meta.workspace_members);
  for (const e of layeringErrors(meta.packages.filter((x) => members.has(x.id)))) ctx.fail(e);
}

/**
 * Replaces comments and the contents of string/char literals with nothing, so that a keyword
 * search sees only code. A small scanner (not regexes): handles nested block comments, escapes,
 * `'"'`, byte strings and raw strings `r#"…"#`. Pure.
 */
export function stripRust(src) {
  let out = '';
  let i = 0;
  const n = src.length;
  while (i < n) {
    const c = src[i];
    const next = src[i + 1];
    if (c === '/' && next === '/') {
      while (i < n && src[i] !== '\n') i += 1;
    } else if (c === '/' && next === '*') {
      let depth = 1;
      i += 2;
      while (i < n && depth > 0) {
        if (src[i] === '/' && src[i + 1] === '*') { depth += 1; i += 2; }
        else if (src[i] === '*' && src[i + 1] === '/') { depth -= 1; i += 2; }
        else i += 1;
      }
      out += ' ';
    } else if ((c === 'r' || (c === 'b' && next === 'r')) && /^(br?|r)#*"/.test(src.slice(i, i + 12)) && !/[\w]/.test(out.slice(-1))) {
      // Raw (byte) string: r"…", r#"…"#, br##"…"##.
      let j = i + (c === 'b' ? 2 : 1);
      let hashes = 0;
      while (src[j] === '#') { hashes += 1; j += 1; }
      const close = `"${'#'.repeat(hashes)}`;
      const end = src.indexOf(close, j + 1);
      i = end < 0 ? n : end + close.length;
      out += '""';
    } else if (c === '"') {
      i += 1;
      while (i < n && src[i] !== '"') i += src[i] === '\\' ? 2 : 1;
      i += 1;
      out += '""';
    } else if (c === "'") {
      // Char literal ('x', '\n', '"', '\u{1F600}') or lifetime ('a): a literal closes within a few chars.
      const m = /^'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'/.exec(src.slice(i, i + 14));
      if (m) { i += m[0].length; out += "''"; }
      else { out += c; i += 1; }
    } else {
      out += c;
      i += 1;
    }
  }
  return out;
}

/** Unsafe-policy errors for one Rust file of a crate that may not use unsafe. Pure. */
export function unsafeFileErrors(file, src) {
  const code = stripRust(src);
  const errors = [];
  if (/\b(allow|expect|warn)\s*\(\s*unsafe_code\b/.test(code)) errors.push(`${file}: lint attribute relaxes unsafe_code`);
  if (/\bunsafe\b/.test(code)) errors.push(`${file}: uses the \`unsafe\` keyword outside mou-render and mou-sim`);
  return errors;
}

function rustFiles(dir) {
  const out = [];
  const abs = path.join(root, dir);
  if (!fs.existsSync(abs)) return out;
  for (const e of fs.readdirSync(abs, { withFileTypes: true })) {
    const rel = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name !== 'target' && e.name !== 'node_modules') out.push(...rustFiles(rel));
    } else if (e.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}

function checkUnsafe(ctx) {
  const dirs = [];
  for (const name of ORDER) {
    if (UNSAFE_ALLOWED.has(name)) continue;
    const f = path.join('crates', name, 'src', 'lib.rs');
    if (!exists(f)) {
      ctx.fail(`${f} not found`);
      continue;
    }
    const src = readText(f);
    const ok = /#!\[forbid\(unsafe_code\)\]/.test(src) || (name === 'mou-wasm' && /#!\[deny\(unsafe_code\)\]/.test(src));
    if (!ok) ctx.fail(`${f}: missing #![forbid(unsafe_code)]`);
    dirs.push(path.join('crates', name));
  }
  // Tests, examples and benches are separate crates for rustc: scan them too. Crates added
  // to the workspace but missing from ORDER are caught by checkLayering, but scan them as well.
  if (exists('crates')) {
    for (const d of fs.readdirSync(path.join(root, 'crates'))) {
      const rel = path.join('crates', d);
      if (!ORDER.includes(d) && !dirs.includes(rel)) dirs.push(rel);
    }
  }
  dirs.push('benches', path.join('apps', 'desktop', 'src-tauri', 'src'));
  const files = [path.join('apps', 'desktop', 'src-tauri', 'build.rs')].filter((f) => exists(f));
  for (const dir of dirs) files.push(...rustFiles(dir));
  for (const f of files) for (const e of unsafeFileErrors(f, readText(f))) ctx.fail(e);
}

function checkWasmBindgen(ctx) {
  const lock = readText('Cargo.lock');
  const locked = [...lock.matchAll(/name = "wasm-bindgen"\r?\nversion = "([^"]+)"/g)].map((m) => m[1]);
  if (locked.length !== 1) {
    ctx.fail(`Cargo.lock has ${locked.length} versions of wasm-bindgen (${locked.join(', ')}), expected exactly 1`);
    return;
  }
  const cli = run('wasm-bindgen', ['--version']);
  if (cli.missing) {
    ctx.warn(`wasm-bindgen CLI not installed: cannot compare with lock version ${locked[0]}`);
    if (ctx.opts.strict) ctx.fail('wasm-bindgen CLI not installed');
    return;
  }
  const v = /(\d+\.\d+\.\d+)/.exec(cli.out)?.[1];
  if (v !== locked[0]) ctx.fail(`wasm-bindgen CLI ${v} differs from Cargo.lock ${locked[0]}`);
}

function loadExceptions() {
  const j = JSON.parse(readText('scripts', 'license-exceptions.json'));
  return j.exceptions ?? [];
}

function report(ctx, label, bad, warn) {
  for (const [n, l] of bad) ctx.fail(`license: ${label} ${n} has "${l}" with no allowed alternative`);
  for (const [n, l] of warn) ctx.warn(`license: ${label} ${n} "${l}"`);
}

/** Crate licenses of the non-workspace packages in `meta`. Outside the allowed list: warning, or
 *  failure under --strict unless listed in scripts/license-exceptions.json. */
function checkCrateLicenses(ctx, meta, label) {
  const members = new Set(meta.workspace_members);
  const exceptions = loadExceptions();
  const bad = [];
  const warn = [];
  let excepted = 0;
  let total = 0;
  for (const p of meta.packages) {
    if (members.has(p.id)) continue;
    total += 1;
    const c = classify(p.license);
    if (c === 'ok') continue;
    const id = `${p.name}@${p.version}`;
    const lic = p.license ?? (p.license_file ? `license-file ${p.license_file}` : 'no license field');
    if (c === 'fail') {
      bad.push([id, lic]);
    } else if (exceptions.some((e) => e.name === p.name && e.license === p.license)) {
      excepted += 1;
    } else if (ctx.opts.strict) {
      bad.push([id, lic]);
    } else {
      warn.push([id, lic]);
    }
  }
  report(ctx, label, bad, warn);
  const summary = `${label}: ${total} packages, ${excepted} accepted exceptions, ${bad.length} failures, ${warn.length} warnings`;
  logged(ctx.name, { shown: 'license summary', out: summary, code: 0 });
  return summary;
}

function checkNpmLicenses(ctx) {
  if (!exists('apps', 'web', 'package.json')) return;
  const nm = path.join(root, 'apps', 'web', 'node_modules');
  if (!fs.existsSync(nm)) {
    ctx.warn('apps/web/node_modules missing: npm licenses not checked');
    return;
  }
  const seen = new Set();
  const exceptions = loadExceptions();
  const bad = [];
  const warn = [];
  let excepted = 0;
  const visit = (name, from) => {
    let dir = from;
    let pj;
    for (;;) {
      const cand = path.join(dir, 'node_modules', name, 'package.json');
      if (fs.existsSync(cand)) { pj = cand; break; }
      const up = path.dirname(path.dirname(dir));
      if (!dir.includes('node_modules')) break;
      dir = up;
    }
    pj ??= path.join(nm, name, 'package.json');
    if (!fs.existsSync(pj) || seen.has(pj)) return;
    seen.add(pj);
    const j = JSON.parse(fs.readFileSync(pj, 'utf8'));
    const lic = typeof j.license === 'string' ? j.license : j.license?.type ?? (j.licenses ?? []).map((l) => l.type).join(' OR ');
    const c = classify(lic);
    const id = `${j.name}@${j.version}`;
    if (c === 'fail') bad.push([id, lic]);
    else if (c !== 'ok') {
      if (exceptions.some((e) => e.name === j.name && e.license === lic)) excepted += 1;
      else if (ctx.opts.strict) bad.push([id, lic || 'no license field']);
      else warn.push([id, lic || 'no license field']);
    }
    for (const dep of Object.keys(j.dependencies ?? {})) visit(dep, path.dirname(pj));
  };
  const top = JSON.parse(readText('apps', 'web', 'package.json'));
  for (const dep of Object.keys(top.dependencies ?? {})) visit(dep, path.join(root, 'apps', 'web'));
  report(ctx, 'npm', bad, warn);
  ctx.note(`${seen.size} npm runtime packages, ${excepted} accepted exceptions`);
}

export default function policy(ctx) {
  const notes = [];
  const meta = metadata(ctx);
  if (meta) {
    checkLayering(ctx, meta);
    notes.push(checkCrateLicenses(ctx, meta, 'workspace'));
  }
  if (exists(desktopManifest)) {
    const dm = metadata(ctx, desktopManifest);
    if (dm) notes.push(checkCrateLicenses(ctx, dm, 'desktop'));
  }
  checkUnsafe(ctx);
  // Unit tests of this file's pure functions (node's built-in runner, no dependencies).
  ctx.sh('node', ['--test', path.join(root, 'scripts', 'checks', 'policy.test.mjs')]);
  checkWasmBindgen(ctx);
  checkNpmLicenses(ctx);
  for (const n of notes) ctx.note(n);
  return ctx.result();
}
