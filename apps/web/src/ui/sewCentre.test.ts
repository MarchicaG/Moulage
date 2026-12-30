import { describe, expect, it } from 'vitest';
import { foldPlace } from './patternLogic';
import { sewCentres } from './SewCentre';

describe('sewCentres', () => {
  it('sends one command: which centres, and the one step of Annulla, are the core\'s', () => {
    const sent: unknown[] = [];
    const client = { dispatch: (c: unknown) => void sent.push(c), getState: () => null, beginGesture: () => 7 };
    sewCentres(client, 3);
    expect(sent).toEqual([{ type: 'sewCentres', piece: 3, gesture: 7 }]);
  });
});

describe('foldPlace', () => {
  const blocked = { type: 'notOnFold', piece: 1, why: 'bent' } as const;
  const open = { pages: { blocked } } as unknown as Parameters<typeof foldPlace>[1];
  const guide = { missing: { why: { type: 'blocked', why: blocked } } } as unknown as Parameters<typeof foldPlace>[2];

  it('is one place: the open print bar, else "Manca", else the table; "Addosso" outside the Cartamodello', () => {
    expect(foldPlace('pattern', open, guide)).toBe('print');
    expect(foldPlace('pattern', { pages: null }, guide)).toBe('ready');
    expect(foldPlace('pattern', { pages: null }, null)).toBe('table');
    expect(foldPlace('body', open, guide)).toBe('worn');
  });
});
