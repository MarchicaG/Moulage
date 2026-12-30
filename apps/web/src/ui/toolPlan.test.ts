import { describe, expect, it } from 'vitest';
import { firstTools, planTools, type Tool, type ToolKind } from './toolPlan';

const tool = (kind: ToolKind, over: Partial<Tool> = {}): Tool => ({ kind, on: false, off: false, warn: false, ...over });
const seam = [tool('zip'), tool('slit'), tool('pocket'), tool('flounce', { off: true })];

describe('gli strumenti di un bordo', () => {
  it('mostra i primi due che ci vanno, il resto sta dietro Altro', () => {
    expect(firstTools(seam)).toEqual(['zip', 'slit']);
    expect(planTools(seam, ['zip', 'slit'], false, null)).toEqual({ shown: ['zip', 'slit'], folded: 2, says: ['zip'] });
    expect(firstTools([tool('zip', { off: true }), tool('pocket')])).toEqual(['pocket']);
  });

  it('quello che il capo ha si vede sempre, anche se sono di più', () => {
    const all = [tool('zip', { on: true }), tool('slit', { on: true }), tool('pocket', { on: true }), tool('flounce', { off: true })];
    expect(planTools(all, firstTools(all), false, null)).toMatchObject({ shown: ['zip', 'slit', 'pocket'], folded: 1 });
    expect(firstTools([tool('band', { on: true, wide: true }), tool('facing')])).toEqual(['band']);
  });

  it('niente sparisce sotto il dito: tolto lo spacco, il suo interruttore resta', () => {
    expect(planTools(seam, ['pocket'], false, 'pocket').shown).toEqual(['pocket']);
    expect(planTools(seam.map((t) => (t.kind === 'slit' ? { ...t, on: true } : t)), ['zip', 'pocket'], false, 'slit').shown).toEqual(['zip', 'slit', 'pocket']);
  });

  it('dice una frase sola, quella di chi si tocca, anche il perché di uno spento', () => {
    expect(planTools(seam, [], true, 'flounce')).toEqual({ shown: ['zip', 'slit', 'pocket', 'flounce'], folded: 0, says: ['flounce'] });
    expect(planTools([tool('zip'), tool('slit', { on: true })], ['zip'], false, null).says).toEqual(['slit']);
  });

  it('un avviso di ciò che si vede non si tace mai, e il motivo di uno spento non parla da sé', () => {
    const lossy = [tool('zip', { warn: true }), tool('slit', { on: true, warn: true }), tool('pocket')];
    expect(planTools(lossy, ['zip', 'slit', 'pocket'], false, null).says).toEqual(['zip', 'slit']);
    expect(planTools(lossy, ['zip', 'slit', 'pocket'], false, 'pocket').says).toEqual(['zip', 'slit', 'pocket']);
    expect(planTools([tool('zip'), tool('pocket', { off: true, warn: true })], ['zip', 'pocket'], false, null).says).toEqual(['zip']);
  });
});
