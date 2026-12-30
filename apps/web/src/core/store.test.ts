import { describe, expect, it, vi } from 'vitest';
import type { UiUpdate } from '../generated';
import { Store } from './store';

const history = (canUndo: boolean) => ({ canUndo, canRedo: false, undoLabel: null, redoLabel: null, step: canUndo ? 1 : 0, loaded: 0 });
const full = (revision: number): UiUpdate => ({
  revision,
  events: [],
  history: history(false),
  avatar: { measurements: [], sizes: [], size: null, form: 1, easeMm: 0, easeMaxMm: 20, easeGainMm: [0, 0, 0], easeReaches: [true, true, true], waistHeld: false, bustHeld: false, fabric: 'tela' },
  lines: { curves: [], symmetry: false },
  pieces: { pieces: [] },
  pattern: { revision: 0, tableMm: [0, 0], pieces: [], seams: [], pages: null, fabric: null, sewing: [], closedAround: false },
  interaction: { mode: 'body', selection: null, hover: 'none', hoverMoves: false, snap: null, gestureActive: false, referenceUnderPointer: null, pullingCloth: false },
  anchors: { enabled: false, points: [] },
  drape: { state: { type: 'off' } },
  guide: { traced: [], closedZones: 0, pieces: 0, printable: false, missing: { why: { type: 'notShown' }, piece: null, curve: null }, hemDropped: false, centreSeams: 0, snug: null },
  sizes: { running: false, checks: [] },
  sketch: { state: 'idle', attempt: 0, problems: [], feedback: '', reason: null, shown: false, discardable: false, previewGesture: null },
  perf: { enabled: false, frameCpuMs: 0, passes: [] },
  system: { adapterName: 'a', backend: 'metal', timestampQuery: false, gpuStatus: 'ok', maxTextureDimension2d: 8192 },
});

describe('Store', () => {
  it('has no state until all sections have arrived', () => {
    const s = new Store();
    s.apply({ revision: 1, events: [], history: history(false) });
    expect(s.getState()).toBeNull();
    s.apply(full(2));
    expect(s.getState()).not.toBeNull();
  });

  it('keeps the identity of untouched sections', () => {
    const s = new Store();
    s.apply(full(1));
    const before = s.getState()!;
    s.apply({ revision: 2, events: [], history: history(true) });
    const after = s.getState()!;
    expect(after).not.toBe(before);
    expect(after.history.canUndo).toBe(true);
    expect(after.avatar).toBe(before.avatar);
    expect(after.perf).toBe(before.perf);
    expect(after.system).toBe(before.system);
  });

  it('delivers events once', () => {
    const s = new Store();
    const got = vi.fn();
    s.onEvent(got);
    s.apply({ revision: 1, events: [{ type: 'historyRepaired' }] });
    s.apply({ revision: 2, events: [] });
    expect(got).toHaveBeenCalledTimes(1);
  });

  it('ignores stale revisions', () => {
    const s = new Store();
    const got = vi.fn();
    s.onEvent(got);
    s.apply(full(5));
    const state = s.getState();
    expect(s.apply({ ...full(5), history: history(true), events: [{ type: 'historyRepaired' }] })).toBe(false);
    expect(s.apply({ ...full(3), history: history(true) })).toBe(false);
    expect(s.getState()).toBe(state);
    expect(got).not.toHaveBeenCalled();
  });

  it('subscribe notifies on change and stops after unsubscribe', () => {
    const s = new Store();
    const l = vi.fn();
    const off = s.subscribe(l);
    s.apply(full(1));
    expect(l).toHaveBeenCalledTimes(1);
    s.apply({ revision: 2, events: [] });
    expect(l).toHaveBeenCalledTimes(1);
    off();
    s.apply(full(3));
    expect(l).toHaveBeenCalledTimes(1);
  });
});
