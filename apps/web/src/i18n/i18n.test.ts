import { afterEach, describe, expect, it } from 'vitest';
import { catalog, fmt, onLanguage, setLanguage, strings } from '.';
import { strings as shared } from '../strings';

afterEach(() => setLanguage('it'));

/** Every text of a part of the catalog with the path to it. */
function leaves(part: unknown, path = ''): [string, string][] {
  if (typeof part === 'string') return [[path, part]];
  if (typeof part !== 'object' || part === null) return [];
  return Object.entries(part).flatMap(([key, value]) => leaves(value, `${path}.${key}`));
}

describe('the catalog', () => {
  it('has the converted screen in both languages', () => {
    const sections = ['mode', 'view', 'viewTitle', 'sizes', 'measurements', 'measurement'] as const;
    for (const section of sections) {
      const en = leaves(catalog.en[section], section);
      const same = new Map(leaves(catalog.it[section], section));
      expect(en.length).toBe(same.size);
      for (const [path, text] of en) expect(text, path).not.toBe(same.get(path));
    }
  });

  it('swaps the live binding, also through strings.ts, and tells who listens', () => {
    const told: string[] = [];
    const stop = onLanguage((lang) => told.push(lang));
    expect(shared.mode.pattern).toBe('Cartamodello');
    setLanguage('en');
    expect(strings.mode.pattern).toBe('Pattern');
    expect(shared).toBe(strings);
    stop();
    setLanguage('it');
    expect(told).toEqual(['en']);
  });
});

describe('the numbers', () => {
  it('have the mark of the language', () => {
    expect([fmt.cm(45), fmt.cm(40), fmt.num(4.5), fmt.num(2, 1)]).toEqual(['4,5 cm', '4 cm', '4,5', '2,0']);
    setLanguage('en');
    expect([fmt.cm(45), fmt.cm(40), fmt.num(4.5), fmt.num(2, 1)]).toEqual(['4.5 cm', '4 cm', '4.5', '2.0']);
  });

  it('are read with either mark', () => {
    for (const lang of ['en', 'it'] as const) {
      setLanguage(lang);
      expect(['4.5', ' 4,5 ', '-3', '.5', ''].map((t) => fmt.parse(t))).toEqual([4.5, 4.5, -3, 0.5, null]);
      expect(['1,2,3', 'x', '4 cm', '1e3'].map((t) => fmt.parse(t))).toEqual([null, null, null, null]);
    }
  });
});
