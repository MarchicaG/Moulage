import { afterEach, describe, expect, it } from 'vitest';
import type { ClosureChip } from '../generated';
import { exampleRefusedText } from '../ui/examplesLogic';
import { slitStep } from '../ui/slitLogic';
import { flyStep, zipState } from '../ui/zipLogic';
import { setLanguage } from '.';
import * as en from './en';
import * as italian from './it';

/** The areas of T7 (M9). */
const AREAS = ['closures', 'lines', 'pieces', 'pattern', 'examples', 'pills', 'errors'] as const;

/** Texts that are the same in the two languages. */
const SAME = ['.zip.length', '.band.height', '.hemDrop', '.lengthUnknown', '.pieceArea', '.frameCpu', '.revision'];

function leaves(part: unknown, path = ''): [string, string][] {
  if (typeof part === 'string') return [[path, part]];
  if (typeof part !== 'object' || part === null) return [];
  return Object.entries(part).flatMap(([key, value]) => leaves(value, `${path}.${key}`));
}

const holes = (text: string): string[] => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort();

afterEach(() => setLanguage('it'));

describe('the areas in English', () => {
  it.each(AREAS)('%s is translated, with the same holes', (area) => {
    const inItalian = new Map(leaves(italian[area]));
    for (const [path, text] of leaves(en[area])) {
      const other = inItalian.get(path)!;
      if (other !== '' && !SAME.includes(path)) expect(text, path).not.toBe(other);
      expect(holes(text), path).toEqual(holes(other));
    }
  });

  it('makes whole sentences of the parts', () => {
    setLanguage('en');
    expect(flyStep({ labelCm: 16, place: 'centreFront' })).toBe(
      'Sew in the 16 cm zip at the centre front with a fly: the fly facing on the right front, the fly guard under the left front; last of all, topstitch the J-stitch',
    );
    expect(slitStep({ labelCm: 20, place: 'centreBack' })).toBe(
      '20 cm slit at the centre back: neaten both edges, press them to the wrong side, sew them down and secure the top with a few backstitches',
    );
    const zip: ClosureChip = { curve: 1, on: true, labelCm: 20, whole: false, askedCm: null, place: 'left', problem: null, note: null, held: null };
    expect(zipState(zip)?.help).toBe('Only on the left. Drag the slider to set the length; double-tap it to remove the zip.');
    expect(exampleRefusedText(null)).toBe('This example does not suit these measurements. Try another one.');
  });
});
