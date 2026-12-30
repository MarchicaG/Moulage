#!/usr/bin/env node
// Single entry point for local and CI verification. See docs/plans/M0.md, section 7.
// --quick also narrows the `test` step to the fast tests (see scripts/checks/test.mjs).
//   node scripts/check.mjs [--strict] [--quick] [--only=a,b] [--update-baseline] [--ci]
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { root, reportDir } from './lib/env.mjs';
import { makeCtx, skip } from './lib/step.mjs';

const STEPS = ['fmt', 'policy', 'assets', 'clippy', 'test', 'typegen', 'wasm', 'web', 'e2e', 'desktop', 'bench', 'golden', 'ci'];
const QUICK = ['fmt', 'policy', 'assets', 'clippy', 'test', 'typegen', 'wasm'];
const KNOWN = new Set(['--strict', '--quick', '--update-baseline', '--ci']);

const args = process.argv.slice(2);
const opts = { strict: false, quick: false, updateBaseline: false, ci: false, only: null };
for (const a of args) {
  if (a.startsWith('--only=')) opts.only = a.slice(7).split(',').filter(Boolean);
  else if (KNOWN.has(a)) opts[a.slice(2).replace(/-(\w)/g, (_, c) => c.toUpperCase())] = true;
  else {
    console.error(`unknown argument: ${a}`);
    process.exit(2);
  }
}
if (opts.only) {
  const bad = opts.only.filter((s) => !STEPS.includes(s));
  if (bad.length) {
    console.error(`unknown step(s): ${bad.join(', ')} (known: ${STEPS.join(', ')})`);
    process.exit(2);
  }
}

let selected = opts.only ?? (opts.quick ? QUICK : STEPS);
if (opts.updateBaseline && !opts.only) selected = ['bench'];

// Only the logs of the steps run now are replaced; the others stay for inspection.
fs.mkdirSync(path.join(reportDir, 'logs'), { recursive: true });
for (const name of selected) fs.rmSync(path.join(reportDir, 'logs', `${name}.log`), { force: true });

const rows = [];
for (const name of selected) {
  const file = path.join(root, 'scripts', 'checks', `${name}.mjs`);
  const t0 = performance.now();
  let res;
  if (!fs.existsSync(file)) {
    res = skip(`scripts/checks/${name}.mjs not present yet`);
  } else {
    process.stdout.write(`> ${name} ...\n`);
    try {
      const mod = await import(pathToFileURL(file).href);
      res = await mod.default(makeCtx(name, opts));
    } catch (e) {
      res = { status: 'fail', failures: [`step crashed: ${e.stack ?? e}`], warnings: [], note: '' };
    }
  }
  if (res.status === 'skip' && opts.strict && !res.allowSkip) {
    res = { ...res, status: 'fail', failures: [`skipped under --strict: ${res.note}`] };
  }
  const ms = Math.round(performance.now() - t0);
  rows.push({ name, status: res.status, ms, note: res.note ?? '', failures: res.failures ?? [], warnings: res.warnings ?? [] });
}

for (const r of rows) {
  for (const f of r.failures) console.log(`\n[${r.name}] FAIL: ${f}`);
  for (const w of r.warnings) console.log(`[${r.name}] warning: ${w}`);
}

const label = { pass: 'PASS', fail: 'FAIL', skip: 'SKIP' };
console.log('\nstep      result  time      note');
console.log('--------  ------  --------  ----');
for (const r of rows) {
  const t = r.ms >= 1000 ? `${(r.ms / 1000).toFixed(1)}s` : `${r.ms}ms`;
  console.log(`${r.name.padEnd(8)}  ${label[r.status].padEnd(6)}  ${t.padEnd(8)}  ${r.note}`);
}

const failed = rows.some((r) => r.status === 'fail');
fs.writeFileSync(
  path.join(reportDir, 'report.json'),
  JSON.stringify({ date: new Date().toISOString(), options: opts, ok: !failed, steps: rows }, null, 2),
);
console.log(failed ? '\nRESULT: FAIL (logs in target/mou-check/logs)' : '\nRESULT: OK');
process.exit(failed ? 1 : 0);
