// Reference garments: runs crates/mou-core/tests/golden.rs and reports how many garments and
// sizes it checked and the worst seam difference. Under --strict fewer than two garments fail.
import fs from 'node:fs';
import path from 'node:path';

const MIN_GARMENTS = 2;

export default function golden(ctx) {
  const dir = path.join(ctx.root, 'tests', 'golden');
  const garments = fs.existsSync(dir)
    ? fs.readdirSync(dir).filter((d) => fs.existsSync(path.join(dir, d, 'project.json')))
    : [];
  if (garments.length < MIN_GARMENTS) {
    const msg = `${garments.length} reference garment(s), at least ${MIN_GARMENTS} wanted`;
    if (ctx.opts.strict) ctx.fail(msg);
    else ctx.warn(msg);
    if (garments.length === 0) return ctx.result();
  }
  const res = ctx.sh('cargo', ['test', '-p', 'mou-core', '--test', 'golden', '--', '--nocapture']);
  const m = /GOLDEN garments=(\d+) sizes=(\d+) worst_seam_mm=([\d.]+)/.exec(res.out);
  if (m) {
    const worst = Number(m[3]).toFixed(2).replace('.', ',');
    ctx.note(`${m[1]} garments x ${m[2]} sizes, worst seam ${worst} mm`);
  } else if (res.ok) {
    ctx.fail('the golden test printed no summary');
  }
  return ctx.result();
}
