// Runs after `test`, which regenerates the TypeScript bindings (D11).
import fs from 'node:fs';
import path from 'node:path';
import { root, exists } from '../lib/env.mjs';
import { skip } from '../lib/step.mjs';

export default function typegen(ctx) {
  const rel = 'apps/web/src/generated';
  if (!exists('apps', 'web', 'src', 'generated')) return skip('no generated bindings yet (T06)');
  const st = ctx.sh('git', ['status', '--porcelain', '--', rel]);
  if (st.ok && st.out.trim()) {
    ctx.fail(`generated bindings differ from the committed ones:\n${st.out.trim()}`);
  }
  const dir = path.join(root, rel);
  for (const f of fs.readdirSync(dir)) {
    if (f.endsWith('.ts') && /\bbigint\b/.test(fs.readFileSync(path.join(dir, f), 'utf8'))) {
      ctx.fail(`${rel}/${f} contains bigint (D8 allows only u32, f32, f64)`);
    }
  }
  return ctx.result();
}
