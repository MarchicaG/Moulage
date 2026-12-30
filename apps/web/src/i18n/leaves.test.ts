import { describe, expect, it } from 'vitest';
import * as en from './en';
import * as italian from './it';

/**
 * Every text of the catalog is translated (M9, T12): a leaf that is the same in the two languages is a sentence left
 * behind, unless it is here with its reason.
 */
const SAME = [
  // The name of the product.
  '.app.appTitle',
  // Numbers, units and signs.
  '.closures.zip.length',
  '.closures.band.height',
  '.lines.hemDrop',
  '.lines.lengthUnknown',
  '.pieces.pieceArea',
  '.table.copiesMark',
  '.table.spreadAdded',
  '.errors.frameCpu',
  '.errors.revision',
  // Only passes on the sentence it is given.
  '.print.nested.refusal.paper',
  // The same word.
  '.body.worn.fabrics.3.name',
  '.file.group',
];
/** Keys of the core, not read by anyone. */
const isKey = (path: string): boolean => path.endsWith('.key');

type Leaf = string | ((...args: never[]) => unknown);

function leaves(part: unknown, path = ''): [string, Leaf][] {
  if (typeof part === 'string') return [[path, part]];
  if (typeof part === 'function') return [[path, part as Leaf]];
  if (typeof part !== 'object' || part === null) return [];
  return Object.entries(part).flatMap(([key, value]) => leaves(value, `${path}.${key}`));
}

/** A function is compared by what it is written as: a sentence that was copied is the same. */
const written = (leaf: Leaf): string => String(leaf);

/** Words no English sentence has, and the accented letters. "come", "due" and "sale" are English too. */
const ITALIAN =
  /[àèéìòù]|\b(il|lo|gli|della?|dell|dei|degli|delle|nel|nella|sul|sulla|alla|che|non|per|con|una?|sono|pezz[oi]|foglio|fogli|cuci\w*|cucitur[ae]|taglia\w*|linea|linee|bordo|cerniera|cinturino|paramontura|tasc[ah]\w*|orlo|vita|davanti|dietro|capo|scollo|manica|tocca|trascina|salva\w*|apri|stampa\w*|annulla)\b/i;

describe('the whole catalog', () => {
  const inItalian = new Map(leaves(italian));
  const inEnglish = leaves(en);

  it('has the same leaves in both languages', () => {
    expect(inEnglish.map(([path]) => path).sort()).toEqual([...inItalian.keys()].sort());
  });

  it('differs between the languages in every leaf but those of the list', () => {
    const same = inEnglish.filter(([path, leaf]) => written(leaf) !== '' && written(leaf) === written(inItalian.get(path)!)).map(([path]) => path).filter((path) => !isKey(path));
    expect(same.sort()).toEqual([...SAME].sort());
  });

  it('has no Italian word in English', () => {
    // The names of the arguments are not read by anyone: only what is between quotes.
    const quoted = (leaf: Leaf): string => (typeof leaf === 'string' ? leaf : (written(leaf).match(/'[^']*'|"[^"]*"|`[^`]*`/g) ?? []).join(' ').replace(/\$\{[^}]*\}/g, ''));
    const left = inEnglish.flatMap(([path, leaf]) => {
      const found = ITALIAN.exec(quoted(leaf));
      return found === null ? [] : [`${path}: "${found[0]}" in ${quoted(leaf)}`];
    });
    expect(left).toEqual([]);
  });
});
