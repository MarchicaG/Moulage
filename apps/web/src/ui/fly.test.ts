import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import type { ClosureChip, FlyProblem, PatternView } from '../generated';
import { strings } from '../strings';
import { extraPaths } from './bandLogic';
import { flyLabels, flyPaths, flyState } from './flyLogic';
import { createPathMemo } from './patternLogic';
import { sewingList } from './readyLogic';
import { lastChanged } from './slitLogic';
import { zipState } from './zipLogic';

const chip = (over: Partial<ClosureChip> = {}): ClosureChip => ({
  curve: 3,
  on: true,
  labelCm: 16,
  whole: false,
  askedCm: null,
  place: 'centreFront',
  problem: null,
  note: null,
  held: null,
  fly: true,
  ...over,
});

const refused = (problem: FlyProblem | null) => ({ closures: [{ curve: 3 }], flies: [{ closure: 0, problem }] }) as unknown as PatternView;

/** The sample table with the centre of the front selected, where the core offers a fly. */
function table(): FakeClient {
  const client = new FakeClient();
  client.showSampleTable();
  client.offerZip(3, true);
  return client;
}

describe('la patta', () => {
  it('l’interruttore c’è solo con la cerniera, e solo dove il nucleo la offre', () => {
    expect(flyState(chip({ fly: undefined }), null)).toBeNull();
    expect(flyState(chip({ on: false }), null)).toBeNull();
    expect(flyState(chip({ labelCm: 0, problem: 'noRoom' }), null)).toBeNull();
    expect(zipState(chip({ fly: undefined }))?.fly).toBeUndefined();
    expect(zipState(chip())?.fly).toMatchObject({ curve: 3, on: true });
    expect(zipState(chip({ on: false }))?.help).toBe(strings.fly.offer);
  });

  it('una frase sola: accesa dice i pezzi, spenta torna quella della cerniera', () => {
    expect(zipState(chip())).toMatchObject({ help: `${strings.fly.on} ${strings.zip.drag}`, tone: 'info', length: '16 cm' });
    expect(zipState(chip({ fly: false }))).toMatchObject({ help: strings.zip.drag, fly: { on: false } });
    expect(zipState(chip({ note: 'moved' }))?.help).toBe(strings.fly.moved);
    expect(zipState(chip({ note: 'moved', fly: false }))?.help).toBe(strings.zip.moved);
    // What stops the zip comes first.
    expect(zipState(chip({ held: 'gathered' }), refused('curved'))).toMatchObject({ help: strings.zip.held, tone: 'warn', fly: { on: true } });
  });

  it('ha una frase per ognuno dei quattro motivi, e si può spegnere lo stesso', () => {
    const keys: FlyProblem[] = ['notWaist', 'curved', 'short', 'shape'];
    expect(Object.keys(strings.fly.problem).sort()).toEqual([...keys].sort());
    expect(new Set(Object.values(strings.fly.problem)).size).toBe(4);
    for (const why of keys) {
      const state = zipState(chip(), refused(why));
      expect(state).toMatchObject({ on: true, length: '16 cm', tone: 'warn', fly: { on: true } });
      expect(state?.help).toBe(`${strings.fly.problem[why]} Resta la cerniera semplice.`);
    }
    // The fly of another line says nothing here.
    expect(zipState(chip({ curve: 9 }), refused('short'))?.tone).toBe('info');
  });

  it('al primo aggiornamento: due pezzi, la linea a J e la lettera sul davanti', () => {
    const client = table();
    client.dispatch({ type: 'setZip', curve: 3, on: true, gesture: 1 });
    const { pattern } = client.getState()!;
    const geometry = client.getPatternGeometry();
    const extras = extraPaths(pattern, geometry, null);
    expect(extras).toMatchObject([
      { key: 'flyFacing-0-0', letter: 'B', fold: null, sewnTo: { piece: 0, curve: 3 } },
      { key: 'flyShield-0-0', letter: 'B', sewnTo: { piece: 0, curve: 3 } },
    ]);
    expect(extras[1]!.fold).not.toBeNull();
    expect([...flyPaths(pattern, geometry)]).toEqual([[0, [{ key: 0, d: expect.stringMatching(/^M30/) as string }]]]);
    const [label, ...rest] = flyLabels(pattern, createPathMemo()(pattern, geometry), geometry, 1);
    expect(rest).toEqual([]);
    // In the margin: the piece is to the right of this edge.
    expect(label).toMatchObject({ letter: 'B', piece: 0, anchor: 'end' });
    expect(label!.dx).toBeLessThan(0);
  });

  it('spenta lascia la cerniera; ogni tocco è un passo solo di Annulla', () => {
    const client = table();
    const step = () => client.getState()!.history.step;
    const kind = () => client.getState()!.pattern.closures?.map((c) => c.kind);
    const start = step();
    client.dispatch({ type: 'setZip', curve: 3, on: true, gesture: 1 });
    expect([kind(), step()]).toEqual([['fly'], start + 1]);
    client.dispatch({ type: 'setFly', curve: 3, on: false, gesture: 2 });
    expect([kind(), step()]).toEqual([['zip'], start + 2]);
    const { pattern, interaction } = client.getState()!;
    expect(pattern.extras).toEqual([]);
    expect(flyPaths(pattern, client.getPatternGeometry()).size).toBe(0);
    expect(zipState(interaction.closure, pattern)).toMatchObject({ on: true, length: '16 cm', fly: { on: false } });
    client.dispatch({ type: 'setFly', curve: 3, on: true, gesture: 3 });
    expect([kind(), step()]).toEqual([['fly'], start + 3]);
    client.dispatch({ type: 'setZip', curve: 3, on: false, gesture: 4 });
    expect([kind(), client.getState()!.pattern.extras]).toEqual([[], []]);
  });

  it('dove non regge non disegna niente: resta la cerniera', () => {
    const client = table();
    client.flyProblem = 'curved';
    client.dispatch({ type: 'setZip', curve: 3, on: true, gesture: 1 });
    const { pattern } = client.getState()!;
    const geometry = client.getPatternGeometry();
    expect(pattern.closures).toHaveLength(1);
    expect(extraPaths(pattern, geometry, null)).toEqual([]);
    expect(flyPaths(pattern, geometry).size).toBe(0);
    expect(flyLabels(pattern, createPathMemo()(pattern, geometry), geometry, 1)).toEqual([]);
  });

  it('ha il suo passo nell’ordine di cucitura, e tra due interruttori conta come la cerniera', () => {
    const step = { kind: 'fly' as const, label: 0, count: 0, closure: 0 };
    expect(sewingList([step], [{ labelCm: 16, place: 'centreFront' } as never])).toEqual([
      'Monta la cerniera di 16 cm al centro davanti con la patta: la finta sul davanti destro, la controfinta sotto il sinistro; per ultima, dal dritto, la cucitura a J',
    ]);
    expect(lastChanged({ zip: chip(), slit: null }, { zip: chip({ fly: false }), slit: null }, 'slit')).toBe('zip');
  });
});
