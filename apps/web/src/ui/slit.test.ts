import { describe, expect, it } from 'vitest';
import type { ClosureChip } from '../generated';
import { sewingList } from './readyLogic';
import { helpOf, lastChanged, oneHelp, slitGrips, slitState, slitStretches } from './slitLogic';
import { zipState } from './zipLogic';

const chip = (over: Partial<ClosureChip> = {}): ClosureChip => ({
  curve: 4,
  on: true,
  labelCm: 20,
  whole: false,
  askedCm: null,
  place: 'line',
  problem: null,
  note: null,
  held: null,
  ...over,
});

describe('lo spacco, a parole', () => {
  it('c’è solo dove la cucitura sale da un orlo', () => {
    expect(slitState(undefined)).toBeNull();
    expect(slitState(chip({ on: false, labelCm: 0, problem: 'notAtHem' }))).toBeNull();
    // Uno che c’era già resta in vista, per toglierlo.
    expect(slitState(chip({ labelCm: 0, problem: 'notAtHem' }))).toMatchObject({ on: true, disabled: false, tone: 'warn' });
  });

  it('dice i cm di quello che c’è, il lato, e perché non si può', () => {
    expect(slitState(chip())).toMatchObject({ on: true, length: '20 cm', tone: 'info' });
    expect(slitState(chip(), 'lines')?.help).not.toContain('maniglia');
    expect(slitState(chip({ on: false }))).toMatchObject({ on: false, length: '', disabled: false });
    expect(slitState(chip({ place: 'left' }))?.help).toMatch(/^Solo a sinistra\. /);
    expect(slitState(chip({ on: false, labelCm: 0, problem: 'noRoom' }))).toMatchObject({ disabled: true, tone: 'warn' });
    expect(slitState(chip({ on: false, labelCm: 0, problem: 'band' }))).toMatchObject({ disabled: true, tone: 'warn', help: expect.stringContaining('cinturino') as string });
    expect(slitState(chip({ held: 'noRoom' }))).toMatchObject({ tone: 'warn', length: '20 cm' });
    expect(slitState(chip({ note: 'short', askedCm: 30 }))?.help).toContain('30 cm');
  });

  it('nessuna frase dello spacco parla come se fosse una cerniera', () => {
    for (const problem of ['gathered', 'taken'] as const) expect(slitState(chip({ on: false, problem }))?.help).not.toContain('erniera');
  });

  it('sul telefono una frase sola: chi avvisa, poi l’ultimo toccato, poi quello acceso', () => {
    const [on, off] = [chip(), chip({ on: false })];
    const say = (zip: ClosureChip, slit: ClosureChip, last: 'zip' | 'slit' | null) => helpOf(zipState(zip)!, slitState(slit)!, last);
    const text = (zip: ClosureChip, slit: ClosureChip) => oneHelp(zipState(zip)!, slitState(slit)!, null).state.help;
    expect(text(off, off)).toMatch(/Cerniera.*spacco/);
    expect(text(off, on)).toMatch(/^Spacco: trascina/);
    expect(text(on, off)).toMatch(/^Cerniera: trascina/);
    expect(text(on, chip({ on: false, problem: 'gathered' }))).toMatch(/^Qui la stoffa/);
    expect(say(off, off, null)).toBe('zip');
    expect(say(off, on, null)).toBe('slit');
    expect(say(on, on, 'slit')).toBe('slit');
    const cannot = chip({ on: false, problem: 'noRoom' });
    expect(say(on, cannot, null)).toBe('slit');
    expect(say(on, cannot, 'zip')).toBe('zip');
    expect(say(on, chip({ held: 'noRoom' }), 'zip')).toBe('slit');
    expect(lastChanged({ zip: off, slit: off }, { zip: off, slit: on }, null)).toBe('slit');
    expect(lastChanged({ zip: off, slit: on }, { zip: on, slit: on }, 'slit')).toBe('zip');
    expect(lastChanged({ zip: on, slit: on }, { zip: on, slit: on }, 'slit')).toBe('slit');
    // Un’altra cucitura riparte da capo; una proposta che cambia non è un tocco.
    expect(lastChanged({ zip: on, slit: on }, { zip: chip({ curve: 5 }), slit: on }, 'slit')).toBeNull();
    expect(lastChanged({ zip: on, slit: off }, { zip: on, slit: chip({ on: false, labelCm: 9 }) }, null)).toBeNull();
  });

  it('i tratti e le maniglie vengono dal core', () => {
    const edge = { closure: 0, piece: 1, edge: 2, label: 1 };
    const down = { ...edge, chainMm: [600, 0] as [number, number], openMm: [580, 600] as [number, number] };
    expect([...slitStretches({ slitEdges: [down, { ...down, piece: 0, openMm: null }] })]).toEqual([[1, [{ edge: 2, dash: '0 580.0 14.0 100000' }]]]);
    expect(slitStretches({ slitEdges: [{ ...down, openMm: [0, 30] }] }).get(1)?.[0]?.dash).toBe('0 0.0 14.0 9 7.0 100000');
    const mark = { closure: 0, piece: 1, edge: 2, end: 'to' as const, stop: true, atMm: [5, 6] as [number, number], along: [0, 1] as [number, number] };
    const pattern = { slits: [{ curve: 7 } as never], slitEdges: [down], slitMarks: [{ ...mark, slider: true }, { ...mark, slider: false }] };
    const [grip, ...others] = slitGrips(pattern);
    expect(others).toEqual([]);
    expect(grip).toMatchObject({ piece: 1, curve: 7, at: [5, 6] });
    // Lungo il contorno si scende: la cucitura sale dall’altra parte, e il pezzo è a destra.
    expect(grip!.up[1]).toBe(-1);
    expect(grip!.inward[0]).toBe(1);
    expect(slitGrips(null)).toEqual([]);
  });

  it('l’ordine di cucitura dice l’altezza e il posto', () => {
    const step = { kind: 'slit' as const, label: 0, count: 0, closure: 0 };
    expect(sewingList([step], [], [{ labelCm: 20, place: 'centreBack' } as never])).toEqual([
      'Spacco di 20 cm al centro dietro: rifinisci i due bordi, stirali verso il rovescio, cucili e ferma la cima',
    ]);
    // La cucitura non parte più dall'orlo: chi la cuce tutta chiude lo spacco.
    const edge = { closure: 0, piece: 0, edge: 1, label: 1, chainMm: [0, 600] as [number, number], openMm: [0, 200] as [number, number] };
    const back = { labelCm: 20, place: 'centreBack' } as never;
    const opening = { openMm: 226, totalMm: 226, whole: false, back: true };
    expect(sewingList([{ kind: 'close', label: 1, count: 1, opening }], [], [back], [edge])[0]).toContain('cuci B con B dal segno dello spacco fino al segno dell’apertura');
    expect(sewingList([{ kind: 'close', label: 1, count: 1, opening }], [], [back], [{ ...edge, label: 0 }])[0]).toContain('dal basso');
    const left = { labelCm: 20, place: 'left' } as never;
    expect(sewingList([{ kind: 'seam', label: 0, count: 2 }], [], [left], [edge])).toEqual([
      'Cuci A con A e B con B; in B a sinistra parti dal segno dello spacco: più giù, fino all’orlo, resta aperta',
    ]);
    expect(sewingList([step])).toEqual(['Rifinisci i bordi dello spacco, stirali verso il rovescio, cucili e ferma la cima']);
  });
});
