#!/usr/bin/env node
// Downloads the MakeHuman data files listed below (base mesh and targets: CC0) at a pinned commit
// into assets/sources/makehuman/ (git-ignored) and verifies SHA-256 against assets/body/sources.lock.json.
// The first run writes the lock. No Python code of MakeHuman (AGPL) is ever fetched.
// The files are untrusted data: this script only writes and hashes them, never executes or parses them.
//   node scripts/fetch-makehuman.mjs
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { root } from './lib/env.mjs';

export const REPO = 'makehumancommunity/makehuman';
export const COMMIT = 'a8bc2d54ff0ac92e78ff71431b1023eda42bf482';
const UA = 'moulage-asset-fetch';
const T = 'makehuman/data/targets';

const MEASURES = [
  'bust-circ', 'underbust-circ', 'waist-circ', 'hips-circ', 'shoulder-dist', 'upperarm-length',
  'lowerarm-length', 'upperleg-height', 'lowerleg-height', 'napetowaist-dist', 'waisttohip-dist', 'neck-height',
];

/** Repository paths to fetch. */
export const FILES = [
  'LICENSE.md',
  'makehuman/data/3dobjs/base.obj',
  ...['african', 'asian', 'caucasian'].map((e) => `${T}/macrodetails/${e}-female-young.target`),
  ...['min', 'max'].map((w) => `${T}/macrodetails/universal-female-young-averagemuscle-${w}weight.target`),
  ...['min', 'max'].map((h) => `${T}/macrodetails/height/female-young-averagemuscle-averageweight-${h}height.target`),
  ...['min', 'max'].map((c) => `${T}/breast/female-young-averagemuscle-averageweight-${c}cup-averagefirmness.target`),
  ...MEASURES.flatMap((m) => ['decr', 'incr'].map((d) => `${T}/measure/measure-${m}-${d}.target`)),
];

export const destDir = path.join(root, 'assets', 'sources', 'makehuman');
export const lockFile = path.join(root, 'assets', 'body', 'sources.lock.json');

const sha256 = (buf) => crypto.createHash('sha256').update(buf).digest('hex');

async function get(url) {
  let last;
  for (let i = 0; i < 3; i++) {
    try {
      const res = await fetch(url, { headers: { 'User-Agent': UA }, signal: AbortSignal.timeout(60_000) });
      if (res.status === 404) return null;
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return Buffer.from(await res.arrayBuffer());
    } catch (e) {
      last = e;
    }
  }
  throw new Error(`${url}: ${last?.message ?? last}`);
}

/** Names in the same directory sharing the first words, to help when an expected file is missing. */
async function similar(file) {
  const dir = path.posix.dirname(file);
  const stem = path.posix.basename(file).split('-').slice(0, 2).join('-');
  const buf = await get(`https://api.github.com/repos/${REPO}/git/trees/${COMMIT}?recursive=1`);
  if (!buf) return [];
  return JSON.parse(buf.toString('utf8')).tree
    .map((e) => e.path)
    .filter((p) => path.posix.dirname(p) === dir && path.posix.basename(p).includes(stem));
}

async function main() {
  const lock = fs.existsSync(lockFile) ? JSON.parse(fs.readFileSync(lockFile, 'utf8')) : null;
  if (lock && lock.commit !== COMMIT) throw new Error(`lock commit ${lock.commit} differs from pinned ${COMMIT}`);
  const entries = lock?.files ?? {};
  const out = {};
  const errors = [];
  let downloaded = 0;

  for (const file of FILES) {
    const dest = path.join(destDir, ...file.split('/'));
    let buf = fs.existsSync(dest) ? fs.readFileSync(dest) : null;
    const want = entries[file]?.sha256;
    if (buf && want && sha256(buf) !== want) {
      console.log(`stale or modified, re-downloading: ${file}`);
      buf = null;
    }
    if (!buf) {
      buf = await get(`https://raw.githubusercontent.com/${REPO}/${COMMIT}/${file}`);
      if (!buf) {
        const names = await similar(file).catch(() => []);
        errors.push(`not found at the pinned commit: ${file}${names.length ? `\n  similar: ${names.join('\n           ')}` : ''}`);
        continue;
      }
      fs.mkdirSync(path.dirname(dest), { recursive: true });
      fs.writeFileSync(dest, buf);
      downloaded++;
    }
    const hash = sha256(buf);
    if (want && hash !== want) {
      errors.push(`hash mismatch: ${file}\n  lock ${want}\n  got  ${hash}`);
      continue;
    }
    out[file] = { sha256: hash, bytes: buf.length };
  }

  if (errors.length) {
    console.error(errors.join('\n'));
    process.exit(1);
  }
  const extra = Object.keys(entries).filter((f) => !FILES.includes(f));
  if (extra.length) console.warn(`lock lists files no longer fetched: ${extra.join(', ')}`);

  if (!lock) {
    fs.mkdirSync(path.dirname(lockFile), { recursive: true });
    fs.writeFileSync(lockFile, `${JSON.stringify({ repo: REPO, commit: COMMIT, files: out }, null, 2)}\n`);
    console.log(`lock written: ${path.relative(root, lockFile)}`);
  }
  const total = Object.values(out).reduce((s, f) => s + f.bytes, 0);
  console.log(`${FILES.length} files ok (${downloaded} downloaded), ${total} bytes, commit ${COMMIT.slice(0, 8)}`);
}

main().catch((e) => {
  console.error(`fetch failed: ${e.message}`);
  process.exit(1);
});
