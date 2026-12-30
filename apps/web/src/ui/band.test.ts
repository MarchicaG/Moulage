import { describe, expect, it } from 'vitest';
import type { BandView, Command, PatternView, SelectionView } from '../generated';
import { BandGesture, bandHeight, bandState } from './bandLogic';

const edge = (curve: number, over: object = {}) => ({ curve, kind: 'free', hem: false, ...over });
/** Two pieces: the waist is line 1 in front and 2 behind, 5 is the hem, 7 a seam. */
const pieces = [
  { id: 0, edges: [edge(1), edge(7, { kind: 'seam' }), edge(5, { hem: true })] },
  { id: 1, edges: [edge(2), edge(7, { kind: 'seam' }), edge(5, { hem: true })] },
];
const band = (over: Partial<BandView> = {}): BandView => ({ curve: 1, heightMm: 45, problem: null, label: 3, ringMm: 724, overlapMm: 30, betterShaped: false, ...over });
const table = (over: object = {}) => ({ pieces, waist: [1, 2], entry: { verdict: 'yes' }, ...over }) as unknown as PatternView;
const line = (id: number): SelectionView => ({ type: 'curve', id }) as SelectionView;
const onEdge = (curve: number): SelectionView => ({ type: 'edge', piece: 0, curve }) as SelectionView;

describe('il cinturino', () => {
  it('si offre sulla vita, sul tavolo e sul corpo, e non altrove', () => {
    for (const s of [onEdge(1), line(1), line(2)]) expect(bandState(table(), s)).toMatchObject({ on: false, heightMm: 40, tone: 'info' });
    for (const s of [onEdge(5), onEdge(7), line(9), null]) expect(bandState(table(), s)).toBeNull();
    expect(bandState(table({ waist: undefined }), line(1))).toBeNull();
    expect(bandState(null, line(1))).toBeNull();
  });
  it('dove il nucleo non sa dire i bordi si può chiedere su un bordo libero, mai su un orlo', () => {
    const half = table({ waist: undefined, entry: { verdict: 'unknown' } });
    expect(bandState(half, line(1))?.on).toBe(false);
    expect(bandState(half, line(5))).toBeNull();
    expect(bandState(half, line(7))).toBeNull();
  });
  it('dice altezza, giro e sormonta; un’altra linea dello stesso bordo ha lo stesso cinturino', () => {
    const on = table({ bands: [band()], bandEdges: [{ band: 0, piece: 0, edge: 0 }, { band: 0, piece: 1, edge: 0 }] });
    const state = { curve: 1, on: true, heightMm: 45, holds: true, help: 'Trascina per l’altezza. Gira 72 cm, più 3 cm per il bottone.', tone: 'info' };
    expect(bandState(on, line(1))).toEqual(state);
    expect(bandState(on, line(2))).toEqual(state);
    expect(bandState(table({ bands: [band({ overlapMm: 0 })] }), line(1))?.help).toBe('Trascina per l’altezza. Gira 72 cm.');
    expect([bandHeight(45), bandHeight(40)]).toEqual(['4,5 cm', '4 cm']);
  });
  it('un rifiuto ha il suo motivo e si può togliere; la vita curva è un consiglio', () => {
    const texts = (['notClosed', 'notAround', 'sewn', 'taken', 'length', 'slit'] as const).map((problem) => {
      const s = bandState(table({ bands: [band({ problem })] }), line(1))!;
      expect(s).toMatchObject({ on: true, holds: false, tone: 'warn' });
      return s.help;
    });
    expect(new Set(texts).size).toBe(6);
    const shaped = bandState(table({ bands: [band({ betterShaped: true })] }), line(1))!;
    expect(shaped).toMatchObject({ holds: true, tone: 'warn' });
    expect(shaped.help).toContain('sagomato');
  });
  it('un trascinamento è un gesto solo', () => {
    const sent: Command[] = [];
    let id = 0;
    const g = new BandGesture(() => ++id, (c) => sent.push(c));
    g.change(1, 45);
    g.change(1, 50);
    g.close();
    g.close();
    expect(sent.map((c) => (c.type === 'edit' ? c.gesture : c.type))).toEqual([1, 1, 'endGesture']);
  });
});
