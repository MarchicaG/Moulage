import { describe, expect, it } from 'vitest';
import type { LinesView, PatternView } from '../generated';
import { catalog, strings } from '../i18n';
import { edgeChoices, lineChoices, referenceChoices } from './keyPathLogic';

const edge = (curve: number, kind: string, lenMm = 100) => ({ curve, kind, lenMm, allowanceMm: 10, dropMm: 0, hem: false, spread: 1, turnDeg: 0, gather: null, asked: null, wheelDeg: 0 });

describe('the lists for the keyboard', () => {
  it('has every edge of the table once, with the words of its row, and no dart', () => {
    const pattern = { pieces: [{ id: 3, edges: [edge(1, 'free', 120), edge(1, 'free', 80), edge(7, 'dart'), edge(2, 'free')] }], seams: [], laps: [] } as unknown as PatternView;
    const [group] = edgeChoices(pattern, []);
    expect(group?.piece).toBe(3);
    expect(group?.edges.map((e) => e.curve)).toEqual([1, 2]);
    expect(group?.edges[0]?.text).toContain('200 mm');
    expect(edgeChoices(null, [])).toEqual([]);
  });

  it('numbers the lines drawn and gives their length', () => {
    const lines = { symmetry: true, curves: [{ id: 4, lengthMm: 122, stale: false }] } as unknown as LinesView;
    expect(lineChoices(lines)).toEqual([{ id: 4, text: `${strings.keys.line(1)} · 12,2 cm` }]);
  });

  it('offers one of each pair of references with the mirror, both without, each with a name', () => {
    expect(referenceChoices(true)).toContain('wristL');
    expect(referenceChoices(true)).not.toContain('wristR');
    expect(referenceChoices(false)).toContain('wristR');
    for (const words of Object.values(catalog)) for (const key of referenceChoices(false)) expect(words.snap.refLine[key]).toBeTruthy();
  });
});
