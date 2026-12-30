// cargo build -> wasm-bindgen --target web -> wasm-opt. Output: apps/web/src/wasm/.
// Usage: node scripts/build-wasm.mjs [--dev]
//   --dev: dev profile, feature `devtools-spans` (spans as performance.measure), debug info kept,
//          no wasm-opt.
//   MOU_MEASURE=1: feature `measure`, the measurement-only hooks of `npm run measure:fall`
//          (M5-T12). Never set for the product: its module has none of them.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { root } from './lib/env.mjs';
import { run } from './lib/run.mjs';

const dev = process.argv.includes('--dev');
const outDir = path.join(root, 'apps', 'web', 'src', 'wasm');
const profile = dev ? 'dev' : 'wasm-release';
const profileDir = dev ? 'debug' : 'wasm-release';

// Features the module may use. wasm32-unknown-unknown enables the first six by default;
// `simd` comes from `+simd128` in .cargo/config.toml (D12).
const WASM_OPT_FEATURES = [
  '--enable-bulk-memory', '--enable-mutable-globals', '--enable-sign-ext',
  '--enable-nontrapping-float-to-int', '--enable-reference-types', '--enable-multivalue', '--enable-simd',
];

function step(res) {
  if (!res.ok) {
    process.stderr.write(res.missing ? `command not found: ${res.shown}\n` : `${res.shown} failed\n${res.out}\n`);
    process.exit(1);
  }
  return res;
}

const measure = process.env.MOU_MEASURE === '1';
const wanted = [...(dev ? ['devtools-spans'] : []), ...(measure ? ['measure'] : [])];
const features = wanted.length > 0 ? ['--features', wanted.join(',')] : [];
step(run('cargo', ['build', '-p', 'mou-wasm', '--target', 'wasm32-unknown-unknown', '--profile', profile, ...features]));
const meta = JSON.parse(step(run('cargo', ['metadata', '--format-version', '1', '--no-deps'])).stdout);
const input = path.join(meta.target_directory, 'wasm32-unknown-unknown', profileDir, 'mou_wasm.wasm');

fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });
step(run('wasm-bindgen', ['--target', 'web', '--out-dir', outDir, '--out-name', 'mou_wasm', ...(dev ? ['--keep-debug'] : []), input]));

const wasm = path.join(outDir, 'mou_wasm_bg.wasm');
if (!dev) {
  const opt = run('wasm-opt', ['-O3', ...WASM_OPT_FEATURES, wasm, '-o', wasm]);
  if (opt.missing) console.warn('build-wasm: wasm-opt not installed, module left unoptimised');
  else step(opt);
}
const buf = fs.readFileSync(wasm);
const gz = zlib.gzipSync(buf, { level: 9 }).length;
const br = zlib.brotliCompressSync(buf).length;
console.log(`build-wasm: wrote ${path.relative(root, wasm)} (${buf.length} B, gzip ${gz} B, brotli ${br} B)`);
