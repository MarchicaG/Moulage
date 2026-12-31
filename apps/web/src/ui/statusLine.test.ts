import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../i18n';
import type { PatternPieceView, SelectionView } from '../generated';
import { statusLine } from './patternLogic';

const piece = (over: Partial<PatternPieceView>) => ({ id: 1, issue: 'snug', refused: null, stale: false, tightPct: 9, loosePct: 21, ...over }) as PatternPieceView;
const selected: SelectionView = { type: 'piece', id: 1 };

afterEach(() => setLanguage('it'));

describe('the percentages of the status line', () => {
  it('says how much a snug piece pulls once, then what it has to spare', () => {
    const text = statusLine([piece({})], [], selected)!.text;
    expect(text.match(/9%/g)).toHaveLength(1);
    // What to do ends its sentence; what is spare elsewhere is said after it, not in a bracket.
    expect(text).toMatch(/agio\. Altrove abbonda del 21%\.$/);
    setLanguage('en');
    expect(statusLine([piece({})], [], selected)!.text).toMatch(/some ease\. Elsewhere it has 21% to spare\.$/);
  });

  it('adds nothing when it has little to spare', () => {
    expect(statusLine([piece({ loosePct: 6 })], [], selected)!.text).not.toContain('abbonda');
  });

  it('gives both numbers after a sentence that says none', () => {
    expect(statusLine([piece({ issue: 'loose' })], [], selected)!.text).toContain('(tira del 9%, abbonda del 21%)');
  });
});
