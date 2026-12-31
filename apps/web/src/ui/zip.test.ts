import { describe, expect, it } from 'vitest';
import type { ClosureChip, SizeCheck } from '../generated';
import { sewingList, sizesSummary } from './readyLogic';
import { CENTRE_BACK, CENTRE_FRONT } from '../generated';
import { centreName, zipSliders, zipState, zipStretches } from './zipLogic';

const chip = (over: Partial<ClosureChip> = {}): ClosureChip => ({
  curve: 4,
  on: true,
  labelCm: 22,
  whole: false,
  askedCm: null,
  place: 'line',
  problem: null,
  note: null,
  held: null,
  ...over,
});

describe('la cerniera, a parole', () => {
  it('senza una cucitura scelta non c’è interruttore', () => {
    expect(zipState(undefined)).toBeNull();
    expect(zipState(null)).toBeNull();
  });

  it('dice la lunghezza solo della cerniera che c’è', () => {
    expect(zipState(chip())).toMatchObject({ on: true, length: '22 cm', disabled: false, tone: 'info' });
    expect(zipState(chip({ on: false, labelCm: 20 }))).toMatchObject({ on: false, length: '', disabled: false });
  });

  it('dove non può stare dice perché, e quella che c’è si toglie lo stesso', () => {
    const off = zipState(chip({ on: false, labelCm: 0, problem: 'gathered' }));
    expect(off).toMatchObject({ disabled: true, tone: 'warn', help: 'Qui la stoffa è arricciata: una cerniera non ci sta.' });
    expect(zipState(chip({ labelCm: 0, problem: 'noRoom' }))).toMatchObject({ on: true, disabled: false, length: '' });
  });

  it('dove il capo non si infilerebbe più dice dove metterla prima', () => {
    const refused = (opens: number) => zipState(chip({ on: false, labelCm: 0, problem: 'shutOut', opens }));
    expect(refused(CENTRE_BACK)).toMatchObject({ disabled: true, tone: 'warn' });
    expect(refused(CENTRE_BACK)?.help).toContain('Il capo si apre al centro dietro. Una cerniera qui prende il posto di quell’apertura, e non ci si entra più. Metti prima una cerniera lì');
    expect(refused(CENTRE_FRONT)?.help).toContain('si apre al centro davanti.');
  });

  it('le note: cucitura più corta, spostata, in fondo, solo a sinistra, ferma prima delle arricciature', () => {
    expect(zipState(chip({ labelCm: 18, askedCm: 22, note: 'short' }))?.help).toContain('22 cm');
    expect(zipState(chip({ note: 'moved' }))?.help).toContain('più corto di 2 cm');
    expect(zipState(chip({ whole: true }))?.help).toContain('a ogni taglia');
    expect(zipState(chip({ place: 'left' }))?.help).toContain('Solo a sinistra');
    expect(zipState(chip({ place: 'right' }))?.help).toContain('Solo a destra');
    expect(zipState(chip({ held: 'gathered', whole: true }))).toMatchObject({ tone: 'warn' });
  });

  it('il centro scelto in Linee ha un nome, il resto no', () => {
    expect(centreName({ type: 'centre', curve: CENTRE_FRONT }, 'lines')).not.toBe(centreName({ type: 'centre', curve: CENTRE_BACK }, 'lines'));
    expect(centreName({ type: 'centre', curve: CENTRE_BACK }, 'pattern')).toBeNull();
    expect(centreName({ type: 'curve', id: 1, kind: 'spline' }, 'lines')).toBeNull();
  });

  it('i tratti e i cursori vengono dal core, per pezzo', () => {
    const edge = { closure: 0, edge: 2, label: 1, chainMm: [0, 300] as [number, number] };
    const stretches = zipStretches({ closureEdges: [{ ...edge, piece: 0, openMm: [0, 220] }, { ...edge, piece: 1, openMm: null }] });
    expect([...stretches]).toEqual([[0, [{ edge: 2, dash: '0 0.0 220.0 100000' }]]]);
    const mark = { closure: 0, piece: 1, edge: 2, end: 'to' as const, stop: true, atMm: [5, 6] as [number, number], along: [0, 1] as [number, number] };
    const pattern = { closureEdges: [], closures: [{ curve: 7 } as never], closureMarks: [{ ...mark, slider: true }, { ...mark, slider: false }] };
    expect(zipSliders(pattern)).toEqual([{ piece: 1, curve: 7, at: [5, 6], along: [0, 1] }]);
    expect(zipSliders(null)).toEqual([]);
  });

  it('l’ordine di cucitura dice la lunghezza e il posto', () => {
    const step = { kind: 'zip' as const, label: 0, count: 0, closure: 0 };
    expect(sewingList([step], [{ labelCm: 22, place: 'centreBack' } as never])).toEqual(['Monta la cerniera di 22 cm al centro dietro']);
    // Two on one side: each says which it is, as the core tells them apart.
    const steps = [step, { ...step, closure: 1 }];
    const zips = [{ labelCm: 20, place: 'left', level: 'top' } as never, { labelCm: 20, place: 'left', level: 'hem' } as never];
    expect(sewingList(steps, zips)).toEqual(['Monta la cerniera di 20 cm sul lato sinistro, in alto', 'Monta la cerniera di 20 cm sul lato sinistro, verso l’orlo']);
    expect(sewingList([step])).toEqual(['Monta la cerniera']);
  });

  it('sotto le taglie, quella in cui la cucitura è più corta', () => {
    const check = (size: number, closureShort: boolean): SizeCheck => ({ size, state: 'ok', worstSeamMm: 0, seamOff: false, closureShort });
    expect(sizesSummary({ checks: [check(38, true), check(40, false)] })).toBe('Alla 38 la cucitura è più corta della cerniera.');
    expect(sizesSummary({ checks: [check(40, false)] })).toBe('');
  });
});
