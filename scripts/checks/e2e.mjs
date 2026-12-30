import { exists } from '../lib/env.mjs';
import { skip } from '../lib/step.mjs';

export default function e2e(ctx) {
  if (!exists('apps', 'web', 'package.json')) return skip('apps/web not present yet (T09)');
  ctx.sh('npm', ['run', 'e2e'], { cwd: ctx.root + '/apps/web' });
  return ctx.result();
}
