import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import type { PatternView, PocketProblem } from '../generated';
import { strings } from '../strings';
import { extraPaths } from './bandLogic';
import { createPathMemo } from './patternLogic';
import { pocketLabels, pocketState, pocketStretches } from './pocketLogic';
import { sewingStepText } from './readyLogic';

const view = (sides: 'both' | 'right' | 'one') => ({ pockets: [{ curve: 2, problem: null, label: 3, sides, openMm: 150 }] }) as unknown as PatternView;

describe('la tasca', () => {
  it('c’è solo dove il nucleo la nomina, e dice che sta dentro', () => {
    expect(pocketState(undefined, null)).toBeNull();
    expect(pocketState({ curve: 2, on: false, problem: null }, null)).toEqual({ curve: 2, on: false, disabled: false, help: 'Un sacco dentro la cucitura del fianco. Sta dentro il capo: addosso non si vede.', tone: 'info' });
  });
  it('messa dice l’apertura e i lati', () => {
    const on = { curve: 2, on: true, problem: null };
    expect(pocketState(on, view('both'))?.help).toBe(`Apertura per la mano di 15 cm. Una per lato. ${strings.pocket.inside}`);
    expect(pocketState(on, view('right'))?.help).toContain('Solo a destra');
    expect(pocketState(on, view('one'))?.help).toBe(`Apertura per la mano di 15 cm. ${strings.pocket.inside}`);
  });
  it('ha una frase per ognuno dei sette motivi; quella che c’è si può togliere', () => {
    const keys: PocketProblem[] = ['short', 'zip', 'slit', 'gathered', 'facing', 'shape', 'unsewn'];
    expect(Object.keys(strings.pocket.problem).sort()).toEqual([...keys].sort());
    expect(new Set(Object.values(strings.pocket.problem)).size).toBe(7);
    for (const problem of keys) {
      expect(pocketState({ curve: 2, on: false, problem }, null)).toMatchObject({ disabled: true, tone: 'warn', help: strings.pocket.problem[problem] });
      expect(pocketState({ curve: 2, on: true, problem }, null)).toMatchObject({ disabled: false });
    }
  });
  it('al primo aggiornamento il sacco è sul tavolo, con il tratto e la lettera sui due pezzi', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.dispatch({ type: 'setPocket', curve: 2, on: true, gesture: 1 });
    const pattern = client.getState()!.pattern;
    const geometry = client.getPatternGeometry();
    expect(extraPaths(pattern, geometry, null)).toMatchObject([{ key: 'pocket-0-0', kind: 'pocket', letter: 'B', sewnTo: { curve: 2 } }]);
    expect([...pocketStretches(pattern).keys()].sort()).toEqual([0, 1]);
    expect(pocketLabels(pattern, createPathMemo()(pattern, geometry), geometry, 1).map((l) => l.letter)).toEqual(['B', 'B']);
    client.dispatch({ type: 'setPocket', curve: 2, on: false, gesture: 2 });
    expect(client.getState()!.pattern.extras).toEqual([]);
  });
  it('ha il suo passo nell’ordine di cucitura', () => {
    expect(sewingStepText({ kind: 'pocket', label: 3, count: 1 })).toBe('Prepara la tasca D: cuci i sacchi sui due pezzi. Cucendo il fianco salta il tratto tra i due cerchietti doppi, poi chiudi i sacchi');
  });
});
