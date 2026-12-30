import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { root, exists } from '../lib/env.mjs';

const DEFAULT_MAX = 5 * 1024 * 1024; // PLAN
const DEFAULT_WARN = 1.5 * 1024 * 1024;

function budget() {
  const defaults = { max: DEFAULT_MAX, warn: DEFAULT_WARN };
  try {
    const v = JSON.parse(fs.readFileSync(path.join(root, 'benches', 'budgets.json'), 'utf8')).wasm_gzip_bytes;
    if (typeof v === 'number') return { ...defaults, max: v };
    if (v && typeof v === 'object') return { max: v.max ?? v.budget ?? defaults.max, warn: v.warn ?? defaults.warn };
  } catch { /* file not there yet: use PLAN defaults */ }
  return defaults;
}

export default function wasm(ctx) {
  ctx.sh('cargo', ['check', '--workspace', '--exclude', 'mou-benches', '--target', 'wasm32-unknown-unknown']);
  if (ctx.opts.quick) return ctx.result();
  if (!ctx.sh('node', ['scripts/build-wasm.mjs']).ok) return ctx.result();
  const file = path.join(root, 'apps', 'web', 'src', 'wasm', 'mou_wasm_bg.wasm');
  if (!exists('apps', 'web', 'src', 'wasm', 'mou_wasm_bg.wasm')) {
    ctx.fail('build-wasm did not produce mou_wasm_bg.wasm');
    return ctx.result();
  }
  const buf = fs.readFileSync(file);
  const gz = zlib.gzipSync(buf, { level: 9 }).length;
  const br = zlib.brotliCompressSync(buf).length;
  const b = budget();
  ctx.note(`wasm ${buf.length} B, gzip ${gz} B, brotli ${br} B`);
  if (gz > b.max) ctx.fail(`wasm gzip ${gz} B exceeds budget ${b.max} B`);
  else if (gz > b.warn) ctx.warn(`wasm gzip ${gz} B above ${b.warn} B`);
  return ctx.result();
}
