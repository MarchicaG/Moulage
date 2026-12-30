import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it } from 'vitest';
import type { ExtraKind } from '../generated';
import { setLanguage } from '../i18n';
import type { ExtraPath } from './bandLogic';
import { ExtraPiece } from './ExtraPiece';

afterEach(() => setLanguage('it'));

const piece = (kind: ExtraKind, name: string): ExtraPath => ({
  key: `${kind}-0-0`, kind, atMm: [0, 0], turned: false, name, outlineD: 'M0 0L80 0L80 90L0 90Z', cutD: '', foldD: '', fold: null, grainD: '', notchD: '',
  centre: [40, 45], sizeMm: [80, 90], letter: 'R', letterAt: [80, 45], sewnTo: null,
});
const label = (kind: ExtraKind, name: string): string | undefined =>
  /data-testid="extra-name-[^>]*>([^<]*)</.exec(renderToStaticMarkup(createElement('svg', null, createElement(ExtraPiece, { piece: piece(kind, name), scale: 0.7 }))))?.[1];

describe('a small added piece', () => {
  it('has one word that says what it is, not where', () => {
    // The first word of these in English is the place: "Left", "Armhole", "Front".
    setLanguage('en');
    expect(label('pocket', 'Left pocket bag, cut 2')).toBe('Pocket');
    expect(label('facing', 'Armhole facing – Front, cut 2 + 2 in fusible interfacing')).toBe('Facing');
    expect(label('frontFacing', 'Button facing – Front, cut 2 + 2 in fusible interfacing')).toBe('Facing');
    // Tall and narrow, with the letter where the name would go: the letter alone.
    const strip = { ...piece('facing', 'Armhole facing – Front, cut 2'), sizeMm: [40, 90] as const, centre: [20, 45] as const, outlineD: 'M0 0L40 0L40 90L0 90Z' };
    const drawn = (letterAt: readonly [number, number]) => renderToStaticMarkup(createElement('svg', null, createElement(ExtraPiece, { piece: { ...strip, letterAt }, scale: 0.7 })));
    expect(drawn([-60, 45])).toContain('>Facing<');
    expect(drawn([22, 30])).not.toContain('>Facing<');
    setLanguage('it');
    expect(label('pocket', 'Sacco tasca sinistra, tagliare 2')).toBe('Sacco');
  });
});
