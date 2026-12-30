#!/usr/bin/env node
// cargo-fuzz runs (nightly, outside the stable workspace). See docs/fuzzing.md.
// Usage: node scripts/fuzz.mjs <read_project|parse_answer|plan_sketch|all> [seconds=600]
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { root } from './lib/env.mjs';

const seeds = {
  read_project: () => [
    ...fs.readdirSync(path.join(root, 'tests/golden'), { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => [`golden-${d.name}.json`, path.join(root, 'tests/golden', d.name, 'project.json')]),
    ...fs.readdirSync(path.join(root, 'tests/files')).filter((f) => f.endsWith('.json'))
      .map((f) => [f, path.join(root, 'tests/files', f)]),
  ],
  parse_answer: () => fs.readdirSync(path.join(root, 'tests/sketches')).filter((f) => f.endsWith('.json'))
    .map((f) => [f, path.join(root, 'tests/sketches', f)]),
  plan_sketch: () => fs.readdirSync(path.join(root, 'tests/sketches')).filter((f) => f.endsWith('.json'))
    .map((f) => [f, path.join(root, 'tests/sketches', f)]),
};

const [, , which = 'all', secs = '600'] = process.argv;
const targets = which === 'all' ? Object.keys(seeds) : [which];
if (!targets.every((t) => t in seeds)) {
  console.error('usage: node scripts/fuzz.mjs <read_project|parse_answer|plan_sketch|all> [seconds]');
  process.exit(2);
}
let failed = false;
for (const t of targets) {
  const corpus = path.join(root, 'fuzz/corpus', t);
  fs.mkdirSync(corpus, { recursive: true });
  for (const [name, src] of seeds[t]()) fs.copyFileSync(src, path.join(corpus, name));
  const r = spawnSync('cargo', ['+nightly', 'fuzz', 'run', t, '--', `-max_total_time=${secs}`, '-max_len=262144', '-timeout=10'],
    { cwd: path.join(root, 'fuzz'), stdio: 'inherit' });
  if (r.status !== 0) failed = true;
}
process.exit(failed ? 1 : 0);
