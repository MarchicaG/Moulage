#!/usr/bin/env node
// Native against wasm32 (M3-T07, review of M2 case 5): the PDFs of the test garments written
// by the engine natively and by the same engine as a wasm module under node, compared.
//
//   node scripts/wasm-parity.mjs
//
// 1. `garments_pdf` (ignored test) writes the documents and the native PDFs and tables to target/wasm-parity/;
// 2. scripts/wasm-parity/ (the engine without a GPU) is built for wasm32-unknown-unknown with the
//    flags of the repository (+simd128), bound for node and run over every document;
// 3. `garments_pdf` (ignored test) compares: the same PDF bytes, or the pieces (the lengths of the
//    edges, the outlines in the frame of each piece) within the tolerance fixed in the test.
//
// Not in scripts/check.mjs: a cold build of the module takes minutes (a warm one under a minute).
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { root } from './lib/env.mjs';
import { run } from './lib/run.mjs';

const work = path.join(root, 'target', 'wasm-parity');
const crate = path.join(work, 'crate');
const out = path.join(work, 'pkg');

function step(res) {
  if (!res.ok) {
    process.stderr.write(`${res.shown} failed\n${res.out}\n`);
    process.exit(1);
  }
  return res;
}

const test = (name) => ['test', '-p', 'mou-core', '--test', 'garments_pdf', name, '--', '--ignored', '--nocapture'];
step(run('cargo', test('wasm_parity_write_the_native_side')));

fs.rmSync(crate, { recursive: true, force: true });
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(crate, 'src'), { recursive: true });
fs.writeFileSync(
  path.join(crate, 'Cargo.toml'),
  fs.readFileSync(path.join(root, 'scripts', 'wasm-parity', 'Cargo.toml.in'), 'utf8').replace('@ROOT@', root),
);
fs.copyFileSync(path.join(root, 'scripts', 'wasm-parity', 'lib.rs'), path.join(crate, 'src', 'lib.rs'));
fs.copyFileSync(path.join(root, 'Cargo.lock'), path.join(crate, 'Cargo.lock'));
const targetDir = path.join(root, 'target', 'wasm-parity-build');
const manifest = path.join(crate, 'Cargo.toml');
step(run('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '--manifest-path', manifest], {
  env: { CARGO_TARGET_DIR: targetDir },
}));
step(run('wasm-bindgen', [
  '--target', 'nodejs', '--out-dir', out,
  path.join(targetDir, 'wasm32-unknown-unknown', 'release', 'mou_wasm_parity.wasm'),
]));

const require = createRequire(import.meta.url);
const module_ = require(path.join(out, 'mou_wasm_parity.js'));
const sizes = { a4: false, a0: true };
let count = 0;
const t0 = performance.now();
for (const file of fs.readdirSync(work).filter((f) => f.endsWith('.doc.json')).sort()) {
  const name = file.slice(0, -'.doc.json'.length);
  const [, , size, paper] = name.split('-');
  const json = fs.readFileSync(path.join(work, file), 'utf8');
  const printed = module_.print(json, Number(size), sizes[paper]);
  fs.writeFileSync(path.join(work, `${name}.wasm.pdf`), printed.pdf);
  fs.writeFileSync(path.join(work, `${name}.wasm.update.json`), printed.update);
  const geometry = printed.geometry;
  fs.writeFileSync(path.join(work, `${name}.wasm.geometry`), Buffer.from(geometry.buffer, geometry.byteOffset, geometry.byteLength));
  printed.free();
  count += 1;
}
console.log(`wasm: ${count} PDFs in ${((performance.now() - t0) / 1000).toFixed(1)} s`);

step(run('cargo', test('wasm_parity_compare')));
console.log('wasm-parity: OK');
