// Test step. Full run (default, --strict, CI): every test of the workspace.
// `--quick`: all unit tests, doc tests and integration tests EXCEPT the ones named in SLOW.
//
// A new test needs no registration: the quick run takes every integration target found by
// `cargo metadata` that is not in SLOW, so it lands in the quick run by default. Only a test that
// turns out slow (golden, long GPU simulations, heavy no_alloc, long proptest) is added here.
// Names are the file names in `tests/` without `.rs`; they are unique across the workspace
// (checked at run time). Durations are from the full run of 2026-12-07 (binaries of 5 s or more,
// most of the 5 s ones being GPU start-up): rerun the full run and refresh the list when it drifts.
import { spawn } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';
import { run, logged } from '../lib/run.mjs';
import { childEnv } from '../lib/env.mjs';

const SLOW = new Set([
  // no_alloc: counting allocator over many frames
  'app_cloth_no_alloc', 'no_alloc', 'gpu_solver_no_alloc', 'mirror_no_alloc', 'app_no_alloc',
  'gpu_normals_no_alloc', 'cloth_no_alloc',
  // golden and long simulations
  'fabric_presets', 'fabric_hold', 'wheel_probe', 'flounce_borders', 'flounce_rest', 'drape_golden', 'sdf_body', 'cloth_pixels', 'hem_level', 'drape_fall',
  'drape_worn_edit', 'fabric_fall', 'fabric_garments', 'drape_scene', 'sleeve_golden', 'app_cloth',
  // long file / tool / proptest runs
  'file_mutations', 'sketch_mutations', 'tool_edit', 'cut_props', 'body_ease', 'nested_pdf', 'cut_traced',
  'spread_incremental', 'cpu_touch', 'export_example_measures',
  // GPU tests (device start-up and shader builds dominate)
  'sdf', 'gpu_collide', 'gpu_state', 'gpu_normals', 'gpu_sew', 'gpu_solver', 'gpu_rest',
  'cpu_reference', 'mirror_offscreen', 'fringe_pixels', 'guide_reference_pixels', 'shell_pixels',
  'pieces_offscreen', 'timers', 'shaders', 'cloth_offscreen', 'background_offscreen',
  'lines_offscreen',
]);

// On a hosted runner (`--ci`) there is no GPU but a software one, too slow for the falls of the cloth: one
// run took the machine down after an hour. There the GPU tests skip themselves: natively, `webgpu` is a
// backend without adapters. Everywhere else a missing GPU is a failure.
const env = process.argv.includes('--ci') ? { WGPU_BACKEND: 'webgpu' } : { MOU_REQUIRE_GPU: '1' };

// Test binaries are built once (`cargo test --no-run`) and run by this script: a pool of workers runs
// them concurrently, then the SERIAL lane runs alone, one binary at a time, with the machine quiet.
// A binary goes in the serial lane when it measures (allocations, time) or talks to the GPU, because
// a parallel neighbour would disturb the first and fight over the device with the second.
// To add one: a name pattern or a name here, with the reason. Names are `target` names; a unit-test
// binary is named `<package>::lib`.
const SERIAL_PATTERNS = [
  /^gpu_/, // GPU device (tests of mou-sim, mou-core)
  /_offscreen$/, // GPU, render to an offscreen target
  /_pixels$/, // GPU, pixel comparisons
];
const SERIAL_NAMES = new Set([
  // GPU (device start-up, shader builds); the GPU names of SLOW above plus the ones found by reading
  // the tests (they build a `Gpu`/`OffscreenTarget`, or run the drape through the app)
  'sdf', 'cpu_reference', 'shaders', 'timers', 'app_frame', 'dress_side', 'fabric_fall', 'drape_fall',
  'drape_golden', 'drape_worn_edit', 'sleeve_probe', 'wheel_probe', 'fabric_hold', 'flounce_borders',
  'flounce_rest',
  // no_alloc binaries that are `harness = false` (no `--test-threads`) or open a GPU device. The CPU-only
  // no_alloc tests run in the pool: the counting allocator is per process, so neighbours cannot touch it.
  'no_alloc', 'app_no_alloc', 'mirror_no_alloc', 'cloth_no_alloc',
  // rewrites apps/web/src/generated/*.ts while sketch_json and sketch_check read SketchProblem.ts
  // (seen failing in parallel: "No such file or directory")
  'export_bindings',
  // timing-sensitive: frame budgets and animation clocks
  'drape_scene', 'app_cloth', 'app_cloth_no_alloc',
  // unit tests that open a GPU device
  'mou-render::lib', 'mou-wasm::lib',
]);

function isSerial(id, name) {
  return SERIAL_NAMES.has(id) || SERIAL_PATTERNS.some((r) => r.test(name));
}

/** Builds every test binary once; returns [{ id, exe, cwd, unit, serial }] or null (failure recorded). */
function build(ctx, args) {
  const r = run('cargo', [...args, '--no-run', '--message-format=json'], { env });
  logged(ctx.name, { ...r, out: r.out.replace(/^\{.*$/gm, '').replace(/\n{2,}/g, '\n') }); // the JSON lines are noise
  const out = [];
  const errors = [];
  for (const line of r.stdout.split('\n')) {
    if (!line.startsWith('{')) continue;
    let m;
    try {
      m = JSON.parse(line);
    } catch {
      continue;
    }
    if (m.reason === 'compiler-message' && m.message?.level === 'error') errors.push(m.message.rendered);
    if (m.reason !== 'compiler-artifact' || !m.executable || !m.profile?.test) continue;
    const cwd = path.dirname(m.manifest_path);
    const pkg = path.basename(cwd);
    const kind = m.target.kind.includes('test') ? 'test' : m.target.kind.includes('bin') ? 'bin' : 'lib';
    const name = m.target.name;
    const id = kind === 'test' ? name : `${pkg}::${kind === 'lib' ? 'lib' : name}`;
    out.push({ id, exe: m.executable, cwd, unit: kind !== 'test', serial: isSerial(id, kind === 'test' ? name : '') });
  }
  if (!r.ok) {
    ctx.fail(`${r.shown} (exit ${r.code})\n${errors.join('\n') || r.out.slice(-4000)}`);
    return null;
  }
  return out;
}

/** Runs one binary; resolves { b, ok, code, out, ms }. */
function runBinary(b, extraArgs) {
  return new Promise((resolve) => {
    const t0 = performance.now();
    let out = '';
    const child = spawn(b.exe, extraArgs, {
      cwd: b.cwd,
      env: childEnv({ ...env, CARGO_MANIFEST_DIR: b.cwd }),
    });
    child.stdout.on('data', (d) => (out += d));
    child.stderr.on('data', (d) => (out += d));
    child.on('error', (e) => resolve({ b, ok: false, code: null, out: `${out}\n${e.message}`, ms: performance.now() - t0 }));
    child.on('close', (code) => resolve({ b, ok: code === 0, code, out, ms: performance.now() - t0 }));
  });
}

/** Pool then serial lane. Records failures with the full output of the failing binary. */
async function runAll(ctx, bins) {
  const cpus = os.availableParallelism();
  const workers = Math.max(2, Math.floor(cpus / 2));
  const threads = Math.max(2, Math.floor(cpus / workers));
  const pool = bins.filter((b) => !b.serial);
  const serial = bins.filter((b) => b.serial);
  const results = [];
  const record = (res) => {
    results.push(res);
    logged(ctx.name, { shown: `${res.b.id} (${res.b.exe}) ${(res.ms / 1000).toFixed(1)}s`, out: res.out, code: res.code });
    if (!res.ok) ctx.fail(`test binary ${res.b.id} failed (exit ${res.code})\n${res.out}`);
  };
  // unit-test binaries first: they hold the most tests, the single-test integration binaries fill the gaps
  // longest first so no worker is left with a long binary at the end: unit tests (most tests), then the SLOW ones
  const weight = (b) => (b.unit ? 2 : SLOW.has(b.id.replace(/^no-default-features /, '')) ? 1 : 0);
  pool.sort((a, b) => weight(b) - weight(a));
  const queue = [...pool];
  const tp = performance.now();
  await Promise.all(
    Array.from({ length: workers }, async () => {
      for (let b = queue.shift(); b; b = queue.shift()) record(await runBinary(b, [`--test-threads=${threads}`]));
    }),
  );
  const ts = performance.now();
  for (const b of serial) record(await runBinary(b, []));
  const phases = { pool: (ts - tp) / 1000, serial: (performance.now() - ts) / 1000 };
  return { results, workers, threads, poolN: pool.length, serialN: serial.length, phases };
}

async function runCompiled(ctx, builds) {
  const t0 = performance.now();
  const bins = [];
  for (const { args, tag } of builds) {
    const got = build(ctx, args);
    if (!got) return;
    bins.push(...got.map((b) => ({ ...b, id: tag + b.id, name: b.id })));
  }
  const tb = performance.now();
  const { results, workers, threads, poolN, serialN, phases } = await runAll(ctx, bins);
  const td = performance.now();
  ctx.sh('cargo', ['test', '--workspace', '--doc'], { env });
  const built = (tb - t0) / 1000;
  const docs = (performance.now() - td) / 1000;
  const wall = (performance.now() - t0) / 1000;
  const slow = [...results].sort((a, b) => b.ms - a.ms).slice(0, 5).map((r) => `${r.b.id} ${(r.ms / 1000).toFixed(0)}s`);
  ctx.note(`${bins.length} binaries (${poolN} in ${workers} workers x ${threads} threads, ${serialN} serial) in ${wall.toFixed(0)}s (build ${built.toFixed(0)}, pool ${phases.pool.toFixed(0)}, serial ${phases.serial.toFixed(0)}, doc ${docs.toFixed(0)}); slowest ${slow.join(', ')}`);
}

/** Integration test targets of the workspace: [{ pkg, name }]. */
function integrationTargets(ctx) {
  const r = run('cargo', ['metadata', '--no-deps', '--format-version', '1']);
  if (!r.ok) {
    ctx.fail(`cargo metadata failed\n${r.out.slice(-2000)}`);
    return null;
  }
  const out = [];
  for (const p of JSON.parse(r.stdout).packages) {
    for (const t of p.targets) if (t.kind.includes('test')) out.push({ pkg: p.name, name: t.name });
  }
  return out;
}

async function quick(ctx) {
  const all = integrationTargets(ctx);
  if (!all) return ctx.result();
  const names = new Set(all.map((t) => t.name));
  if (names.size !== all.length) {
    ctx.fail('two integration tests share a name: the slow list works by name, rename one');
    return ctx.result();
  }
  for (const s of SLOW) if (!names.has(s)) ctx.warn(`scripts/checks/test.mjs: SLOW lists "${s}", which no longer exists`);
  const fast = all.filter((t) => !SLOW.has(t.name));
  const args = ['test', '--workspace', '--lib', '--bins'];
  for (const t of fast) args.push('--test', t.name);
  await runCompiled(ctx, [{ args, tag: '' }]);
  ctx.note(`quick: ${fast.length} of ${all.length} integration tests (the rest, and mou-core without default features and tracy, only in the full run)`);
  return ctx.result();
}

export default async function test(ctx) {
  if (ctx.opts.quick) return quick(ctx);
  await runCompiled(ctx, [
    { args: ['test', '--workspace'], tag: '' },
    { args: ['test', '-p', 'mou-core', '--no-default-features'], tag: 'no-default-features ' },
  ]);
  ctx.sh('cargo', ['check', '-p', 'mou-core', '--features', 'tracy']);
  return ctx.result();
}
