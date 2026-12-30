import fs from 'node:fs';
import path from 'node:path';
import { root, exists } from '../lib/env.mjs';
import { skip } from '../lib/step.mjs';
import { hasTool, run } from '../lib/run.mjs';

/** Validates YAML with whatever parser is around (ruby, then python); null if none. */
function yamlError(file) {
  const rb = run('ruby', ['-ryaml', '-e', 'YAML.load_file(ARGV[0])', file]);
  if (!rb.missing) return rb.ok ? '' : rb.out.trim();
  const py = run('python3', ['-I', '-c', 'import sys,yaml;yaml.safe_load(open(sys.argv[1]))', file]);
  if (!py.missing && !/No module named/.test(py.out)) return py.ok ? '' : py.out.trim();
  return null;
}

export default function ci(ctx) {
  if (!exists('.github', 'workflows')) return skip('no .github/workflows yet (T03)');
  const dir = path.join(root, '.github', 'workflows');
  let unchecked = false;
  for (const f of ['ci.yml', 'bench.yml', 'pages.yml']) {
    const p = path.join(dir, f);
    if (!fs.existsSync(p)) {
      ctx.fail(`missing workflow: .github/workflows/${f}`);
      continue;
    }
    const err = yamlError(p);
    if (err === null) unchecked = true;
    else if (err) ctx.fail(`invalid YAML in ${f}:\n${err}`);
  }
  if (unchecked) ctx.warn('no YAML parser (ruby/python3 with PyYAML): syntax not checked');
  if (hasTool('actionlint', ['-version'])) {
    ctx.sh('actionlint', []);
  } else {
    ctx.note('actionlint not installed');
  }
  return ctx.result();
}
