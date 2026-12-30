import { exists } from '../lib/env.mjs';
import { skip } from '../lib/step.mjs';

export default function web(ctx) {
  if (!exists('apps', 'web', 'package.json')) return skip('apps/web not present yet (T09)');
  const cwd = ctx.root + '/apps/web';
  if (!exists('apps', 'web', 'node_modules')) {
    if (!ctx.sh('npm', ['ci'], { cwd }).ok) return ctx.result();
  }
  for (const s of ['typecheck', 'test', 'build']) {
    if (!ctx.sh('npm', ['run', s], { cwd }).ok) break;
  }
  return ctx.result();
}
