import { describe, expect, it } from 'vitest';
import type { Event } from '../generated';
import { strings } from '../strings';
import { FakeClient } from './fakeClient';

describe('FakeClient traceReference (M3-T33)', () => {
  it('adds one smooth line, selected, one undo step, and refuses to trace it again', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    c.dispatch({ type: 'setMode', mode: 'lines' });
    c.hoverReference('waist');
    expect(c.getState()?.interaction.referenceUnderPointer).toBe('waist');
    c.dispatch({ type: 'traceReference', line: 'waist' });
    const curves = c.getState()?.lines.curves ?? [];
    expect(curves).toHaveLength(1);
    expect(curves[0]).toMatchObject({ kind: 'spline', closed: true });
    expect(c.getState()?.interaction).toMatchObject({ selection: { type: 'curve', id: curves[0]?.id }, referenceUnderPointer: null });
    expect(c.getState()?.history.undoLabel).toEqual({ type: 'drawLine' });
    expect(events).toEqual([]);

    c.dispatch({ type: 'traceReference', line: 'waist' });
    expect(c.getState()?.lines.curves).toHaveLength(1);
    expect(events.at(-1)).toMatchObject({ type: 'commandRejected', reason: 'overlapsLine' });
    expect(strings.rejectReason.overlapsLine).toBe("Qui c'è già una linea: Ricalca non ne mette un'altra sopra.");
  });

  it('with the mirror on traces half a ring and refuses the middle line', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    c.setLines({ curves: [], symmetry: true });
    c.dispatch({ type: 'traceReference', line: 'hips' });
    c.dispatch({ type: 'traceReference', line: 'armholeR' });
    expect(c.getState()?.lines.curves.map((l) => l.closed)).toEqual([false, true]);
    c.dispatch({ type: 'traceReference', line: 'armholeL' });
    c.dispatch({ type: 'traceReference', line: 'centerFront' });
    expect(c.getState()?.lines.curves).toHaveLength(2);
    expect(events.filter((e) => e.type === 'commandRejected')).toHaveLength(2);
  });

  it('reports the traced references in the guide facts and lights a reference without an update (M5-T01)', () => {
    const c = new FakeClient();
    c.setLines({ curves: [], symmetry: true });
    expect(c.getState()?.guide).toEqual({ traced: [], closedZones: 0, pieces: 0, printable: false, missing: { why: { type: 'notShown' }, piece: null, curve: null }, hemDropped: false, centreSeams: 0, snug: null });
    c.dispatch({ type: 'traceReference', line: 'waist' });
    c.dispatch({ type: 'traceReference', line: 'sideR' });
    expect(c.getState()?.guide.traced).toEqual(['centerFront', 'centerBack', 'waist', 'sideL', 'sideR']);
    const revision = c.store.getRevision();
    c.dispatch({ type: 'highlightReference', line: 'hips' });
    expect(c.highlightedReference).toBe('hips');
    expect(c.store.getRevision()).toBe(revision);
    c.dispatch({ type: 'highlightReference', line: null });
    expect(c.highlightedReference).toBeNull();
  });
});
