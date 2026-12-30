import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SeamLabel } from './patternLogic';
import { labelRect, rectsTouch, selectedLetters, thinLabels } from './patternLogic';
import { COMPACT_BELOW_PX, COMPACT_QUERY, isCompactWidth } from './layoutLogic';
import { SplitView } from './SplitView';

describe('the compact threshold', () => {
  it('is below 600 px, 600 included in the split view', () => {
    expect(COMPACT_BELOW_PX).toBe(600);
    expect([320, 390, 599, 599.5].map(isCompactWidth)).toEqual([true, true, true, true]);
    expect([600, 700, 1440].map(isCompactWidth)).toEqual([false, false, false]);
    expect(COMPACT_QUERY).toContain('599.98px');
  });
});

function stubMedia(matches: boolean) {
  vi.stubGlobal('matchMedia', () => ({ matches, addEventListener() {}, removeEventListener() {} }));
}

describe('the tabs of the table', () => {
  afterEach(() => vi.unstubAllGlobals());
  const render = () =>
    renderToStaticMarkup(createElement(SplitView, { first: createElement('i', { id: 'body' }), second: createElement('b', { id: 'table' }) }));

  it('keep both panes mounted and hide only the one that is not shown', () => {
    stubMedia(true);
    const html = render();
    expect(html).toContain('data-split="tabs"');
    expect(html).toContain('id="body"');
    expect(html).toContain('id="table"');
    expect(html).toContain('data-testid="tab-body"');
    // The table is the tab shown first; the body is there, hidden, with its state.
    expect(html.match(/data-hidden="true"/g)).toHaveLength(1);
    expect(html).not.toContain('split-divider');
  });
  it('are not there on a wide window: the divided view as before', () => {
    stubMedia(false);
    const html = render();
    expect(html).not.toContain('split-tabs');
    expect(html).not.toContain('data-hidden');
    expect(html).toContain('split-divider');
  });
});

function label(key: string, letter: string, x: number, y: number, over: Partial<SeamLabel> = {}): SeamLabel {
  return { key, piece: 0, letter, text: letter, off: false, gathered: false, x, y, dx: 0, dy: 0, anchor: 'middle', size: 13, ...over };
}

describe('thinning the letters of the seams', () => {
  it('keeps every letter that is apart', () => {
    const ls = [label('a', 'A', 0, 0), label('b', 'B', 100, 0)];
    expect(thinLabels(ls, 1)).toEqual(ls);
  });
  it('drops a letter that touches another and keeps the order of the rest', () => {
    const ls = [label('a', 'A', 0, 0), label('b', 'B', 5, 0), label('c', 'C', 100, 0)];
    expect(thinLabels(ls, 1).map((l) => l.letter)).toEqual(['A', 'C']);
  });
  it('is a matter of screen pixels: zoomed in the same two letters are apart', () => {
    const ls = [label('a', 'A', 0, 0), label('b', 'B', 5, 0)];
    expect(thinLabels(ls, 1)).toHaveLength(1);
    expect(thinLabels(ls, 10)).toHaveLength(2);
  });
  it('keeps the letter of the selected seam, then the ones that are off', () => {
    const ls = [label('a', 'A', 0, 0), label('b', 'B', 5, 0, { off: true }), label('c', 'C', 8, 0)];
    expect(thinLabels(ls, 1).map((l) => l.letter)).toEqual(['B']);
    expect(thinLabels(ls, 1, new Set(['C'])).map((l) => l.letter)).toEqual(['C']);
  });
  it('drops a letter that touches the name of a piece', () => {
    const ls = [label('a', 'A', 0, 0), label('b', 'B', 100, 0)];
    expect(thinLabels(ls, 1, new Set(), [[-10, -10, 10, 10]]).map((l) => l.letter)).toEqual(['B']);
  });
  it('knows the rectangle of a label by its anchor', () => {
    const end = labelRect(label('a', 'A', 10, 10, { anchor: 'end', dx: -5 }), 1);
    const start = labelRect(label('a', 'A', 10, 10, { anchor: 'start', dx: 5 }), 1);
    expect(end[2]).toBeCloseTo(5);
    expect(start[0]).toBeCloseTo(15);
    expect(rectsTouch(end, start)).toBe(false);
  });
  it('finds the letters of the seam of the selected edge', () => {
    const pattern = {
      pieces: [{ id: 0, edges: [{ curve: 7, kind: 'seam' }] }],
      seams: [{ label: 1, kind: 'seam', sides: [{ piece: 0, edge: 0 }, { piece: 1, edge: 0 }], diffMm: null }],
    } as never;
    expect([...selectedLetters(pattern, { type: 'edge', piece: 0, curve: 7 } as never)]).toEqual(['B']);
    expect(selectedLetters(pattern, null).size).toBe(0);
  });
});
