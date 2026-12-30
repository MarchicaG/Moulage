import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import type { CurveView, InteractionView, LinesView } from '../generated';
import { strings } from '../strings';
import { LinesBarView, TraceChipView } from './LinesBar';
import { barState, ChipHold, linesSignature, rememberReference, traceOffer, TRACE_GRACE_MS, cursorFor, hemText, innerCutText, lengthText, pushToast, showHint, showMoveHint, snapLabel, TOAST_ACTION_MS, TOAST_MAX, TOAST_MS, toastMs, toastText } from './linesLogic';

const curve = (over: Partial<CurveView> = {}): CurveView => ({
  id: 3,
  kind: 'spline',
  nodeCount: 2,
  closed: false,
  lengthMm: 415,
  stale: false,
  problem: null,
  dropMm: 0,
  fanDeg: null,
  innerCutMm: null,
  ...over,
});
const lines = (...curves: CurveView[]): LinesView => ({ curves, symmetry: false });
const inter = (over: Partial<InteractionView>): InteractionView => ({
  mode: 'lines',
  selection: null,
  hover: 'none',
  hoverMoves: false,
  snap: null,
  gestureActive: false,
  referenceUnderPointer: null,
  pullingCloth: false,
  ...over,
});

describe('contextual bar state', () => {
  it('is hidden without selection and outside Linee', () => {
    expect(barState(inter({}), lines())).toBeNull();
    expect(barState(inter({ mode: 'body', selection: { type: 'node', id: 1 } }), lines())).toBeNull();
    expect(barState(null, null)).toBeNull();
  });

  it('a node offers only the delete', () => {
    expect(barState(inter({ selection: { type: 'node', id: 1 } }), lines())).toEqual({ type: 'node' });
  });

  it('a curve shows its kind and its length in cm', () => {
    const s = barState(inter({ selection: { type: 'curve', id: 3, kind: 'geodesic' } }), lines(curve()));
    expect(s).toEqual({ type: 'curve', kind: 'geodesic', length: '41,5 cm', hem: null, inner: null });
  });

  it('a line that ends inside a piece says it becomes a dart (D31)', () => {
    const sel = inter({ selection: { type: 'curve', id: 3, kind: 'geodesic' } });
    expect(barState(sel, lines(curve({ innerCutMm: 32 })))).toMatchObject({ inner: { short: 'pince di 3,2 cm' } });
    expect(innerCutText(30)?.title).toContain('entra nel pezzo per 3 cm');
    expect(innerCutText(null)).toBeNull();
    expect(innerCutText(Number.NaN)).toBeNull();
  });

  it('a lengthened hem says how much more the garment goes down, and the fan (D98)', () => {
    const sel = inter({ selection: { type: 'curve', id: 3, kind: 'spline' } });
    expect(barState(sel, lines(curve({ dropMm: 500, fanDeg: 45 })))).toMatchObject({
      hem: { short: '+50 cm · a ruota', title: 'Da questa linea il capo scende ancora di 50 cm. In fondo si apre a ruota.' },
    });
    expect(hemText(525, null)).toEqual({ short: '+52,5 cm', title: 'Da questa linea il capo scende ancora di 52,5 cm.' });
    expect(hemText(0, 90)?.short).toBe('a ruota');
    expect(hemText(0, null)).toBeNull();
  });

  it('provisional lengths: dash when 0, "circa" when stale', () => {
    const sel = inter({ selection: { type: 'curve', id: 3, kind: 'spline' } });
    expect(barState(sel, lines(curve({ lengthMm: 0, stale: true })))).toMatchObject({ length: '—' });
    expect(barState(sel, lines())).toMatchObject({ length: '—' });
    expect(lengthText(415, true)).toBe('circa 41,5 cm');
    expect(lengthText(Number.NaN, false)).toBe('—');
  });
});

describe('contextual bar markup', () => {
  const html = (state: Parameters<typeof LinesBarView>[0]['state']) =>
    renderToStaticMarkup(createElement(LinesBarView, { state, onKind: () => {}, onDelete: () => {} }));

  it('a curve: kind buttons with the current one pressed, length, "Elimina"', () => {
    const h = html({ type: 'curve', kind: 'geodesic', length: '41,5 cm', hem: null, inner: null });
    for (const id of ['ctx-kind', 'ctx-kind-spline', 'ctx-kind-geodesic', 'ctx-length', 'ctx-delete']) {
      expect(h).toContain(`data-testid="${id}"`);
    }
    expect(h).toMatch(/aria-pressed="true"[^>]*data-testid="ctx-kind-geodesic"|data-testid="ctx-kind-geodesic"[^>]*aria-pressed="true"/);
    expect(h).toContain('41,5 cm');
    expect(h).toContain('>Elimina<');
    expect(h).toContain(strings.curveKind.spline);
  });

  it('a lengthened hem: its words beside the length', () => {
    expect(html({ type: 'curve', kind: 'spline', length: '80,0 cm', hem: null, inner: null })).not.toContain('ctx-hem');
    const h = html({ type: 'curve', kind: 'spline', length: '80,0 cm', hem: hemText(500, 45), inner: null });
    expect(h).toContain('data-testid="ctx-hem"');
    expect(h).toContain('+50 cm · a ruota');
  });

  it('a line that cuts into a piece: its words beside the length', () => {
    const h = html({ type: 'curve', kind: 'geodesic', length: '20,0 cm', hem: null, inner: innerCutText(30) });
    expect(h).toContain('data-testid="ctx-inner-cut"');
    expect(h).toContain('pince di 3 cm');
  });

  it('a node: only "Elimina punto"', () => {
    const h = html({ type: 'node' });
    expect(h).toContain('>Elimina punto<');
    expect(h).not.toContain('ctx-kind');
    expect(h).not.toContain('ctx-length');
  });
});

describe('commands of the bar', () => {
  it('the commands are the ones the core expects, each with a fresh gesture', () => {
    // The same dispatches LinesBar makes, against the fake client.
    const client = new FakeClient();
    client.dispatch({ type: 'setMode', mode: 'lines' });
    client.select({ type: 'curve', id: 3, kind: 'spline' });
    client.dispatch({ type: 'edit', edit: { type: 'setCurveKind', id: 3, kind: 'geodesic' }, gesture: client.beginGesture() });
    client.dispatch({ type: 'deleteSelection', gesture: client.beginGesture() });
    expect(client.dispatched.slice(-2)).toEqual([
      { type: 'edit', edit: { type: 'setCurveKind', id: 3, kind: 'geodesic' }, gesture: 1 },
      { type: 'deleteSelection', gesture: 2 },
    ]);
    expect(client.getState()?.interaction.selection).toBeNull();
  });
});

describe('snap chip, cursor, hint', () => {
  it('names every kind of snap', () => {
    expect(snapLabel(null)).toBeNull();
    expect(snapLabel({ type: 'node' })).toBe('Punto');
    expect(snapLabel({ type: 'curve' })).toBe('Linea');
    expect(snapLabel({ type: 'landmark', key: 'bustApexL' })).toBe('Punta del seno sinistro');
    expect(snapLabel({ type: 'refLine', key: 'waist' })).toBe('Linea della vita');
  });

  it('the cursor follows the hover in Linee, and on nodes and lines beside the table', () => {
    expect(cursorFor('lines', 'node', { moves: true })).toBe('grab');
    expect(cursorFor('lines', 'curve', { moves: true, gestureActive: true })).toBe('grabbing');
    // A line nobody tapped: a tap selects it, a drag draws.
    expect(cursorFor('lines', 'node')).toBe('pointer');
    expect(cursorFor('lines', 'node', { gestureActive: true })).toBe('crosshair');
    expect(cursorFor('lines', 'body', { gestureActive: true })).toBe('crosshair');
    expect(cursorFor('lines', 'curve')).toBe('pointer');
    expect(cursorFor('lines', 'body')).toBe('crosshair');
    expect(cursorFor('lines', 'background')).toBe('');
    expect(cursorFor('lines', 'none')).toBe('');
    expect(cursorFor('body', 'curve')).toBe('');
    expect(cursorFor('body', 'cloth')).toBe('grab');
    // Pressed is not pulled: a click, the right button, Alt (review of D160, M1).
    expect(cursorFor('body', 'cloth', { gestureActive: true })).toBe('grab');
    expect(cursorFor('body', 'cloth', { gestureActive: true, pullingCloth: true })).toBe('grabbing');
    expect(cursorFor('body', 'none', { gestureActive: true })).toBe('');
    expect(cursorFor('pieces', 'region')).toBe('pointer');
    expect(cursorFor('pieces', 'piece')).toBe('pointer');
    expect(cursorFor('pieces', 'body')).toBe('');
    expect(cursorFor('pattern', 'node', { moves: true })).toBe('grab');
    expect(cursorFor('pattern', 'curve', { moves: true })).toBe('grab');
    expect(cursorFor('pattern', 'body')).toBe('');
  });

  it('the hint shows in Linee while there is no line', () => {
    expect(showHint('lines', lines())).toBe(true);
    expect(showHint('lines', lines(curve()))).toBe(false);
    expect(showHint('body', lines())).toBe(false);
    expect(showHint('lines', null)).toBe(false);
  });
});

describe('how a line is moved', () => {
  it('is said while there are lines and none is selected, until one was moved', () => {
    expect(showMoveHint(inter({}), lines(curve()), false)).toBe(true);
    expect(showMoveHint(inter({}), lines(curve()), true)).toBe(false);
    expect(showMoveHint(inter({}), lines(), false)).toBe(false);
    expect(showMoveHint(inter({ selection: { type: 'curve', id: 3, kind: 'spline' } }), lines(curve()), false)).toBe(false);
    expect(showMoveHint(inter({ mode: 'pieces' }), lines(curve()), false)).toBe(false);
  });
});

describe('toasts', () => {
  it('turns rejections and repairs into text', () => {
    expect(toastText({ type: 'commandRejected', reason: 'offBody', detail: '' })).toBe('Parti da un punto sul corpo.');
    expect(toastText({ type: 'historyRepaired' })).toBe(strings.historyRepaired);
    expect(toastText({ type: 'exportReady', bytes: 10, pages: 2, paper: 'a4', size: 44, warnings: [] })).toBeNull();
  });

  it('the same text is one toast, and only the last few stay', () => {
    let l = pushToast([], 1, 'a');
    l = pushToast(l, 2, 'b');
    l = pushToast(l, 3, 'a');
    expect(l).toEqual([
      { id: 2, text: 'b' },
      { id: 3, text: 'a' },
    ]);
    for (let i = 0; i < 6; i++) l = pushToast(l, 10 + i, `t${i}`);
    expect(l).toHaveLength(TOAST_MAX);
    expect(l.at(-1)?.text).toBe('t5');
  });

  it('a long sentence stays as long as it takes to read it', () => {
    expect(toastMs('Parti da un punto sul corpo.', false)).toBe(TOAST_MS);
    expect(toastMs('Breve', true)).toBe(TOAST_ACTION_MS);
    expect(toastMs(strings.rejectReason.notWearable, false)).toBeGreaterThan(2 * TOAST_MS);
    expect(toastMs('x'.repeat(1000), false)).toBe(10_000);
  });

  it('events from the client reach listeners, as the Toasts component uses them', () => {
    const client = new FakeClient();
    const seen: (string | null)[] = [];
    client.onEvent((e) => seen.push(toastText(e)));
    client.push({ events: [{ type: 'commandRejected', reason: 'invalidCurve', detail: '' }] });
    expect(seen).toEqual([strings.rejectReason.invalidCurve]);
  });
});

describe('chip Ricalca', () => {
  it('forgetting releases a pointer that never left the chip', () => {
    const hold = new ChipHold();
    hold.held = true;
    hold.forget();
    expect(hold.held).toBe(false);
  });

  it('a traced line changes the signature of the lines, a tap that traces nothing does not', () => {
    expect(linesSignature(lines(curve()))).toBe(linesSignature(lines(curve())));
    expect(linesSignature(lines(curve()))).not.toBe(linesSignature(lines(curve(), curve({ id: 4 }))));
    expect(linesSignature(lines(curve()))).not.toBe(linesSignature(lines(curve({ lengthMm: 300 }))));
  });
});

describe('chip Ricalca: shown, hidden, kept', () => {
  it('is offered in Linee only, for the reference under the pointer or the one remembered', () => {
    expect(traceOffer(null, 'waist')).toBeNull();
    expect(traceOffer(inter({ mode: 'body' }), 'waist')).toBeNull();
    expect(traceOffer(inter({ mode: 'lines', referenceUnderPointer: null }), null)).toBeNull();
    expect(traceOffer(inter({ mode: 'lines', referenceUnderPointer: 'bust' }), 'waist')).toBe('bust');
    expect(traceOffer(inter({ mode: 'lines', referenceUnderPointer: null }), 'waist')).toBe('waist');
  });

  it('lingers for 4 s after the pointer leaves: remembered until the timer forgets it', () => {
    expect(TRACE_GRACE_MS).toBe(4000);
    const left = inter({ mode: 'lines', referenceUnderPointer: null, snap: null, gestureActive: false });
    expect(rememberReference(left, 'hips')).toBe('hips');
  });

  it('a mouse and a finger both remember: hover names it, a touch snap names it, a press elsewhere forgets', () => {
    expect(rememberReference(inter({ mode: 'lines', referenceUnderPointer: 'bust' }), null)).toBe('bust');
    const touch = inter({ mode: 'lines', referenceUnderPointer: null, snap: { type: 'refLine', key: 'waist' } });
    expect(rememberReference(touch, null)).toBe('waist');
    const press = inter({ mode: 'lines', referenceUnderPointer: null, snap: null, gestureActive: true });
    expect(rememberReference(press, 'waist')).toBeNull();
    expect(rememberReference(inter({ mode: 'body' }), 'waist')).toBeNull();
    expect(rememberReference(null, 'waist')).toBeNull();
  });

  it('the chip says the line and is disabled while a gesture locks the UI', () => {
    const on = renderToStaticMarkup(createElement(TraceChipView, { line: 'waist', locked: false, onTrace() {}, onHold() {} }));
    expect(on).toContain('Ricalca la vita');
    expect(on).not.toContain('disabled');
    const off = renderToStaticMarkup(createElement(TraceChipView, { line: 'waist', locked: true, onTrace() {}, onHold() {} }));
    expect(off).toContain('disabled');
  });
});
