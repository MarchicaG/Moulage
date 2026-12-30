// Body asset check (M1): licences, source lock, no external sources in git, size budget.
// SKIP while no .moubody exists. See docs/plans/M1.md, task T04.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { root, exists } from '../lib/env.mjs';
import { run } from '../lib/run.mjs';
import { skip } from '../lib/step.mjs';

const bodyDir = path.join(root, 'assets', 'body');
const readJson = (f) => JSON.parse(fs.readFileSync(f, 'utf8'));

export default function assets(ctx) {
  const bodies = fs.existsSync(bodyDir) ? fs.readdirSync(bodyDir).filter((f) => f.endsWith('.moubody')) : [];
  // Not under --strict: the asset is born in T10, after which the step always runs.
  if (bodies.length === 0) return { ...skip('no assets/body/*.moubody yet'), allowSkip: true };

  for (const f of ['SOURCES.md', 'LICENSE-CC0.txt']) {
    if (!exists('assets', 'body', f)) ctx.fail(`assets/body/${f} is missing`);
  }

  // Source lock: well formed, and the local copies (not versioned, may be absent) match it.
  const lockFile = path.join(bodyDir, 'sources.lock.json');
  let lock = null;
  try {
    lock = readJson(lockFile);
  } catch (e) {
    ctx.fail(`assets/body/sources.lock.json unreadable: ${e.message}`);
  }
  if (lock) {
    const entries = Object.entries(lock.files ?? {});
    if (!/^[0-9a-f]{40}$/.test(lock.commit ?? '') || entries.length === 0) {
      ctx.fail('assets/body/sources.lock.json: needs a 40-hex "commit" and a non-empty "files"');
    }
    for (const [file, e] of entries) {
      if (!/^[0-9a-f]{64}$/.test(e.sha256 ?? '') || !Number.isInteger(e.bytes)) {
        ctx.fail(`sources.lock.json: bad entry for ${file}`);
        continue;
      }
      if (/\.py$/.test(file)) ctx.fail(`sources.lock.json lists code (AGPL): ${file}`);
      const local = path.join(root, 'assets', 'sources', 'makehuman', ...file.split('/'));
      if (fs.existsSync(local) && crypto.createHash('sha256').update(fs.readFileSync(local)).digest('hex') !== e.sha256) {
        ctx.fail(`assets/sources/makehuman/${file} does not match the lock (run node scripts/fetch-makehuman.mjs)`);
      }
    }
  }

  // External sources must never be versioned.
  const tracked = run('git', ['ls-files', '--', 'assets/sources']);
  if (tracked.ok && tracked.stdout.trim()) ctx.fail(`files under assets/sources/ are tracked by git:\n${tracked.stdout.trim()}`);

  // Size budget.
  const budget = readJson(path.join(root, 'benches', 'budgets.json')).body_asset_bytes;
  const size = bodies.reduce((s, f) => s + fs.statSync(path.join(bodyDir, f)).size, 0);
  if (!budget) ctx.fail('benches/budgets.json has no body_asset_bytes');
  else if (size > budget.max) ctx.fail(`body asset is ${size} bytes, budget ${budget.max}`);
  else if (budget.warn && size > budget.warn) ctx.warn(`body asset is ${size} bytes, above the warning level ${budget.warn}`);
  ctx.note(`${bodies.join(', ')} ${size} bytes`);
  return ctx.result();
}
