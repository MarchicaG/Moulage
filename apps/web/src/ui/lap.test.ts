import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { CENTRE_BACK, CENTRE_FRONT } from '../generated';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { setLanguage } from '../i18n';
import { strings } from '../strings';
import { CentreChips } from './EdgeReadout';
import { buttonsShut, lapLabels, lapPaths } from './lapLogic';
import { centreChoice, createPathMemo } from './patternLogic';
import { backLapLabels, sewingList, sewingStepText } from './readyLogic';

/** The front of the mirrored sample, its centre selected. */
function selected(): FakeClient {
  const client = new FakeClient();
  client.showMirroredSampleTable();
  client.select({ type: 'edge', piece: 0, curve: CENTRE_FRONT });
  return client;
}
const choiceOf = (c: FakeClient) => centreChoice(c.getState()!.pattern, c.getState()!.interaction.selection);

describe('l’abbottonatura', () => {
  it('buttons that would shut the wearer out are greyed, and say where a zip goes first', () => {
    const chips = (shut: string | null) => renderToStaticMarkup(createElement(CentreChips, { choice: choiceOf(selected())!, locked: false, onKind: () => undefined, onButtons: () => undefined, shut }));
    const button = (html: string) => /<button[^>]*data-testid="centre-buttons"[^>]*>/.exec(html)?.[0] ?? '';
    for (const lang of ['en', 'it'] as const) {
      setLanguage(lang);
      const { first, instead, none } = strings.table.buttonsShut;
      expect(buttonsShut(undefined)).toBeNull();
      expect(buttonsShut({ curve: CENTRE_FRONT, zip: CENTRE_BACK })).toBe(first(strings.zip.place.centreBack));
      expect(buttonsShut({ curve: CENTRE_BACK, zip: CENTRE_FRONT })).toBe(first(strings.zip.place.centreFront));
      expect(buttonsShut({ curve: CENTRE_BACK, zip: CENTRE_BACK })).toBe(instead);
      expect(buttonsShut({ curve: CENTRE_BACK, zip: null })).toBe(none);
      const html = chips(instead);
      expect(button(html)).toContain('aria-disabled="true"');
      expect(html).toContain(instead);
      expect(button(chips(null))).not.toContain('aria-disabled');
    }
    setLanguage('it');
  });

  it('un tocco mette sormonta, asole e bottoni al primo aggiornamento, e la scelta lo dice', () => {
    const client = selected();
    client.dispatch({ type: 'setButtons', curve: CENTRE_FRONT, mm: 15, gesture: 1 });
    const pattern = client.getState()!.pattern;
    expect(choiceOf(client)).toMatchObject({ current: 'buttons', buttonMm: 15, problem: null });
    const lap = lapPaths(pattern, client.getPatternGeometry()).get(0)![0]!;
    expect(lap).toMatchObject({ radiusMm: 7.5 });
    expect(lap.buttons).toHaveLength(2);
    expect(lap.stripD).toContain('Z');
    expect(lap.holesD.match(/M/g)).toHaveLength(2);
    expect(lapLabels(pattern, createPathMemo()(pattern, client.getPatternGeometry()), 1).length).toBeGreaterThan(0);
  });
  it('tolti i bottoni non resta niente', () => {
    const client = selected();
    client.dispatch({ type: 'setButtons', curve: CENTRE_FRONT, mm: 10, gesture: 1 });
    client.dispatch({ type: 'setButtons', curve: CENTRE_FRONT, mm: null, gesture: 2 });
    expect(lapPaths(client.getState()!.pattern, client.getPatternGeometry()).size).toBe(0);
    expect(choiceOf(client)?.current).toBe('fold');
  });
  it('ha i suoi due passi nell’ordine di cucitura', () => {
    expect(sewingStepText({ kind: 'lap', label: 0, count: 1 })).toContain('paramontura davanti');
    // Davanti or dietro as the centre of the lap that carries the letter of the step.
    const lap = (piece: number, label: number) => ({ piece, edge: 0, label });
    const on = (id: number, centre: number) => ({ id, edges: [{ centre }] });
    const back = backLapLabels({ pieces: [on(1, CENTRE_FRONT), on(2, CENTRE_BACK)], laps: [lap(1, 3), lap(2, 5)] } as never);
    const steps = [3, 5].map((label) => ({ kind: 'lap' as const, label, count: 1 }));
    expect(sewingList(steps, [], [], [], back)).toEqual([
      'Cuci la paramontura davanti sul bordo dell’abbottonatura e rivoltala dentro',
      'Cuci la paramontura dietro sul bordo dell’abbottonatura e rivoltala dentro',
    ]);
    expect(sewingStepText({ kind: 'buttons', label: 0, count: 0 })).toBe('Fai le asole sul lato destro e attacca i bottoni sul sinistro');
  });
});
