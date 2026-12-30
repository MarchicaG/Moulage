import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import type { BandView, Command, FacingProblem, FacingView, PatternView, SelectionView } from '../generated';
import { FACING_DEFAULT_MM } from '../generated';
import { strings } from '../strings';
import { bandLabels, bandState, extraPaths, facingFoldLabel } from './bandLogic';
import { bandTap, facingState, facingTap, inOneStep } from './facingLogic';
import { createPathMemo } from './patternLogic';
import { sewingStepText } from './readyLogic';

const edge = (curve: number, over: object = {}) => ({ curve, kind: 'free', hem: false, ...over });
/** Two pieces: the waist is line 1 in front and 2 behind, 4 the neckline, 5 the hem. */
const pieces = [
  { id: 0, edges: [edge(1), edge(4), edge(5, { hem: true })] },
  { id: 1, edges: [edge(2), edge(5, { hem: true })] },
];
const facing = (over: Partial<FacingView> = {}): FacingView => ({ curve: 1, widthMm: 60, problem: null, label: 3, at: null, ringMm: 724, turned: false, ...over });
const band: BandView = { curve: 1, heightMm: 45, problem: null, label: 3, ringMm: 724, overlapMm: 30, betterShaped: false };
const table = (over: object = {}) => ({ pieces, waist: [1, 2], faceable: [1, 2, 4], entry: { verdict: 'yes' }, ...over }) as unknown as PatternView;
const line = (id: number): SelectionView => ({ type: 'curve', id }) as SelectionView;
const inside = strings.facing.inside;

describe('la paramontura', () => {
  it('si offre solo sulle linee che il nucleo nomina, e dice che sta dentro', () => {
    for (const id of [1, 2, 4]) expect(facingState(table(), line(id))).toMatchObject({ on: false, entry: null, tone: 'info' });
    expect(facingState(table(), line(4))?.help).toBe('Paramontura: una striscia di tessuto che rifinisce il bordo. Sta dentro il capo: addosso non si vede.');
    expect(facingState(table(), line(5))).toBeNull();
    expect(facingState(table({ faceable: undefined }), line(4))).toBeNull();
    expect(facingState(table(), null)).toBeNull();
  });
  it('accesa dice la larghezza, anche da un’altra linea dello stesso bordo e anche se `faceable` tace', () => {
    const on = table({ faceable: undefined, facings: [facing()], facingEdges: [{ band: 0, piece: 0, edge: 0 }, { band: 0, piece: 1, edge: 0 }] });
    for (const id of [1, 2]) expect(facingState(on, line(id))).toEqual({ curve: 1, on: true, entry: 1, help: `Larga 6 cm. ${inside}`, tone: 'info' });
    expect(facingState(table({ facings: [facing({ widthMm: 59.97 })] }), line(1))?.help).toBe(`Larga 6 cm. ${inside}`);
    const narrow = table({ facings: [facing({ widthMm: 45, turned: true })] });
    expect(facingState(narrow, line(1))?.help).toBe(`Qui ci sta larga solo 4,5 cm. ${strings.facing.turned} ${inside}`);
  });
  it('ha una frase per ogni motivo del nucleo', () => {
    const keys: FacingProblem[] = ['notClosed', 'sewn', 'taken', 'band', 'slit', 'gathered', 'narrow', 'shape', 'collar'];
    expect(Object.keys(strings.facing.problem).sort()).toEqual([...keys].sort());
    expect(new Set(Object.values(strings.facing.problem)).size).toBe(keys.length);
    for (const problem of keys.filter((k) => k !== 'band')) {
      expect(facingState(table({ facings: [facing({ problem })] }), line(1))).toMatchObject({ on: true, tone: 'warn', help: strings.facing.problem[problem] });
    }
  });
  it('con il cinturino è una scelta sola', () => {
    const banded = table({ bands: [band], facings: [facing({ problem: 'band' })] });
    const off = facingState(banded, line(1))!;
    expect(off).toMatchObject({ on: false, entry: 1, help: `${strings.facing.insteadOfBand} ${inside}` });
    expect(facingTap(off, 1)).toEqual([
      { type: 'setBand', curve: 1, mm: null },
      { type: 'setFacing', curve: 1, mm: FACING_DEFAULT_MM },
    ]);
    expect(facingTap(facingState(table({ facings: [facing()] }), line(1))!, null)).toEqual([{ type: 'setFacing', curve: 1, mm: null }]);
    const on = bandState(table({ facings: [facing()] }), line(1))!;
    expect(bandTap(on, 1)).toEqual([
      { type: 'setFacing', curve: 1, mm: null },
      { type: 'setBand', curve: 1, mm: 40 },
    ]);
    expect(bandTap(bandState(banded, line(1))!, 1)).toEqual([{ type: 'setBand', curve: 1, mm: null }]);
  });
  it('un tocco è un gesto solo, chiuso', () => {
    const sent: Command[] = [];
    let id = 0;
    inOneStep(() => ++id, (c) => sent.push(c), [{ type: 'setBand', curve: 1, mm: null }, { type: 'setFacing', curve: 1, mm: 60 }]);
    expect(sent.map((c) => [c.type, c.type === 'edit' || c.type === 'endGesture' ? c.gesture : null])).toEqual([['edit', 1], ['edit', 1], ['endGesture', 1]]);
  });
  it('al primo aggiornamento il pezzo è sul tavolo, con la lettera sul bordo', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.dispatch({ type: 'edit', edit: { type: 'setFacing', curve: 0, mm: FACING_DEFAULT_MM }, gesture: null });
    const pattern = client.getState()!.pattern;
    const [piece] = extraPaths(pattern, client.getPatternGeometry(), null);
    expect(piece).toMatchObject({ key: 'facing-0-0', kind: 'facing', letter: 'B', sewnTo: { curve: 0 } });
    const paths = createPathMemo()(pattern, client.getPatternGeometry());
    // The waist is on both pieces.
    expect(bandLabels(pattern, paths, 1).map((l) => [l.key.split('-')[0], l.letter])).toEqual([['facing', 'B'], ['facing', 'B']]);
    client.dispatch({ type: 'edit', edit: { type: 'setFacing', curve: 0, mm: null }, gesture: null });
    expect(client.getState()!.pattern.extras).toEqual([]);
  });
  it('la chiave di un pezzo distingue cinturino e paramontura', () => {
    const span = { offset: 0, count: 0 };
    const extra = (kind: 'waistband' | 'facing') => ({ kind, band: 0, part: 0, parts: 1, name: '', label: 0, atMm: [0, 0], lenMm: 0, heightMm: 0, outline: span, cutLine: span, fold: span, grain: span, notches: span, letterMm: [0, 0] });
    const paths = extraPaths({ pieces: [], extras: [extra('facing'), extra('waistband')] } as unknown as PatternView, new Float32Array(), null);
    expect(paths.map((p) => p.key)).toEqual(['facing-0-0', 'waistband-0-0']);
  });
  it('sulla piega dice «piega», fuori dal pezzo, se ci sta', () => {
    const piece = { fold: [[0, 60], [0, 0]], centre: [40, 30] } as const;
    const at = facingFoldLabel(piece, 1)!;
    expect(at[0]).toBeCloseTo(-11);
    expect(at[1]).toBeCloseTo(30);
    expect(facingFoldLabel(piece, 0.3)).toBeNull();
    expect(facingFoldLabel({ ...piece, fold: null }, 1)).toBeNull();
  });
  it('ha il suo passo nell’ordine di cucitura', () => {
    expect(sewingStepText({ kind: 'facing', label: 2, count: 1 })).toBe('Cuci la paramontura sul bordo e rivoltala dentro: C con C');
  });
});
