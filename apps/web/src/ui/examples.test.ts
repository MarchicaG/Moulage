import { describe, expect, it } from 'vitest';
import type { LinesView, PiecesView } from '../generated';
import { exampleFromUrl, isExample } from '../core/examples';
import type { SketchView } from '../generated';
import { exampleFailureNotice } from './ExampleButtons';
import { strings } from '../strings';
import { documentEmpty, exampleRefusedText, showExamplesHint } from './examplesLogic';

const lines = (curves: number): LinesView => ({
  curves: Array.from({ length: curves }, (_, i) => ({ id: i }) as LinesView['curves'][number]),
  symmetry: false,
});
const pieces = (n: number): PiecesView => ({
  pieces: Array.from({ length: n }, (_, i) => ({ id: i }) as PiecesView['pieces'][number]),
});

describe('examples', () => {
  it('reads ?esempio= from the address', () => {
    expect(exampleFromUrl('?esempio=gonna')).toBe('gonna');
    expect(exampleFromUrl('?e2e=1&esempio=corpetto')).toBe('corpetto');
    expect(exampleFromUrl('?esempio=gonna-ruota')).toBe('gonna-ruota');
    expect(exampleFromUrl('?esempio=corpetto-manica')).toBe('corpetto-manica');
    expect(exampleFromUrl('?esempio=manica-sbuffo')).toBe('manica-sbuffo');
    expect(exampleFromUrl('?esempio=manica-lunga')).toBe('manica-lunga');
    expect(exampleFromUrl('?esempio=pantaloni')).toBe('pantaloni');
    expect(exampleFromUrl('?esempio=pantaloni-patta')).toBe('pantaloni-patta');
    expect(exampleFromUrl('?esempio=tuta')).toBe('tuta');
    expect(exampleFromUrl('?esempio=abito-lungo')).toBe('abito-lungo');
    expect(exampleFromUrl('?esempio=abito')).toBe('abito');
    expect(exampleFromUrl('?esempio=abito-monospalla')).toBe('abito-monospalla');
    expect(exampleFromUrl('?esempio=gonna-volant')).toBe('gonna-volant');
    expect(exampleFromUrl('?esempio=abito-volant')).toBe('abito-volant');
    expect(exampleFromUrl('?esempio=giacca')).toBeNull();
    expect(exampleFromUrl('')).toBeNull();
    expect(isExample(null)).toBe(false);
  });

  it('offers the examples on an empty document, not beside the table', () => {
    expect(documentEmpty(lines(0), pieces(0))).toBe(true);
    expect(documentEmpty(lines(1), pieces(0))).toBe(false);
    expect(documentEmpty(lines(0), pieces(1))).toBe(false);
    expect(showExamplesHint('body', lines(0), pieces(0))).toBe(true);
    expect(showExamplesHint('lines', lines(0), pieces(0))).toBe(true);
    expect(showExamplesHint('pattern', lines(0), pieces(0))).toBe(false);
    expect(showExamplesHint('body', lines(2), pieces(0))).toBe(false);
    expect(showExamplesHint('body', null, null)).toBe(false);
  });
});

describe('an example the check refused', () => {
  const view = (state: SketchView['state'], type?: string): SketchView =>
    ({ state, attempt: 1, problems: type === undefined ? [] : [{ type }], feedback: '', reason: null }) as unknown as SketchView;

  it('says it does not fit these measures, with the reason when there are words for it', () => {
    expect(exampleRefusedText(view('refused', 'blocked'))).toBe('Questo esempio non si adatta a queste misure: il capo non si potrebbe stampare.');
    expect(exampleRefusedText(view('refused', 'tight'))).toContain('troppo stretto');
  });

  it('has the plain sentence for a key without words, or without a view', () => {
    expect(exampleRefusedText(view('refused', 'twin'))).toBe('Questo esempio non si adatta a queste misure.');
    expect(exampleRefusedText(view('declined'))).toBe('Questo esempio non si adatta a queste misure.');
    expect(exampleRefusedText(null)).toBe(strings.exampleRefused.replace('{why}', ''));
  });
});

describe('example failures', () => {
  it('says something when the sketch of an example times out', () => {
    expect(exampleFailureNotice(new Error('sketch timed out'), null)).toBe(strings.exampleTimedOut);
    expect(exampleFailureNotice(new Error('other'), null)).toBeNull();
  });
});
