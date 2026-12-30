// SPDX expression check: at least one alternative (OR) must be fully allowed.
const ALLOWED = [/^MIT$/, /^Apache-2\.0$/, /^BSD(-\d-Clause.*)?$/, /^ISC$/, /^Zlib$/, /^Unicode-.*$/, /^BSL-1\.0$/, /^CC0-1\.0$/, /^0BSD$/, /^Unlicense$/];
const DENY = /GPL/;

const termId = (t) => t.replace(/[()]/g, '').trim().split(/\s+WITH\s+/)[0].replace(/\+$/, '');
const inList = (list, id) => list.some((re) => re.test(id));

/** Returns 'ok' | 'warn' | 'fail' | 'unknown'. */
export function classify(expr) {
  if (!expr) return 'unknown';
  const norm = expr.replace(/\//g, ' OR ').replace(/\s+/g, ' ');
  let best = 'fail';
  for (const alt of norm.split(/\s+OR\s+/i)) {
    const terms = alt.split(/\s+AND\s+/i).map(termId).filter(Boolean);
    let r = 'ok';
    for (const t of terms) {
      if (inList(ALLOWED, t)) continue;
      if (DENY.test(t)) r = 'fail';
      else if (r === 'fail') continue; // never leave 'fail' within one alternative
      else r = 'warn'; // MPL-2.0 or unknown: needs a recorded exception
    }
    if (r === 'ok') return 'ok';
    if (r === 'warn' && best === 'fail') best = 'warn';
  }
  return best;
}
