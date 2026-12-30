import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { CurveView, PieceStatus, PieceView } from '../generated';
import { strings } from '../strings';
import { LineProblem } from './LineProblem';
import { PieceChips, selectChip } from './PieceChips';
import { areaText, cssColor, lineWarnings, pieceLabel, statusText } from './piecesLogic';

const piece = (id: number, status: PieceStatus, over: Partial<PieceView> = {}): PieceView => ({
  id,
  name: '',
  copies: 'one',
  cut: 'one',
  color: 0xe69f00,
  status,
  areaMm2: 0,
  ...over,
});
const curve = (id: number, problem: CurveView['problem']): CurveView => ({
  id,
  kind: 'spline',
  nodeCount: 2,
  closed: false,
  lengthMm: 100,
  stale: false,
  problem,
  dropMm: 0,
  fanDeg: null,
  innerCutMm: null,
});

describe('piece texts', () => {
  it('names an unnamed piece by its place and uses the given name otherwise', () => {
    const ps = [piece(4, { type: 'ok' }), piece(7, { type: 'ok' }, { name: 'Davanti' })];
    expect(pieceLabel(ps, 4)).toBe('Pezzo 1');
    expect(pieceLabel(ps, 7)).toBe('Davanti');
  });

  it('has a sentence for every status, and none for an active piece', () => {
    const ps = [piece(1, { type: 'ok' }, { name: 'Davanti' }), piece(2, { type: 'twin', of: 1 })];
    expect(statusText({ type: 'ok' }, ps)).toBe('');
    expect(statusText({ type: 'waiting' }, ps)).toBe(strings.pieceStatus.waiting);
    expect(statusText({ type: 'notDisk' }, ps)).toContain('o ha un’altra zona chiusa al suo interno');
    expect(statusText({ type: 'notWearable' }, ps)).toBe(strings.pieceStatus.notWearable);
    expect(statusText({ type: 'twin', of: 1 }, ps)).toContain('Davanti');
    expect(statusText({ type: 'twin', of: 1 }, ps)).not.toContain('{other}');
  });

  it('formats area and color', () => {
    expect(areaText(123456)).toBe('1235 cm²');
    expect(areaText(0)).toBe('');
    expect(cssColor(0x0072b2)).toBe('#0072b2');
    expect(cssColor(0x0000ff)).toBe('#0000ff');
  });

  it('warns once per defective curve, named by place', () => {
    const w = lineWarnings([curve(5, null), curve(9, 'overlap'), curve(11, 'selfContact')]);
    expect(w.map((x) => x.id)).toEqual([9, 11]);
    expect(w[0]!.text).toMatch(/^Linea 2 /);
    expect(renderToStaticMarkup(createElement(LineProblem, { warnings: [] }))).toBe('');
    expect(renderToStaticMarkup(createElement(LineProblem, { warnings: w }))).toContain('data-problem="overlap"');
  });
});

describe('FakeClient pieces', () => {
  it('renames a piece, rejects a bad name, and deletes the selected piece', () => {
    const c = new FakeClient();
    c.setPieces([piece(1, { type: 'ok' }), piece(2, { type: 'waiting' })]);
    const events: string[] = [];
    c.onEvent((e) => events.push(e.type === 'commandRejected' ? e.reason : e.type));
    const g = c.beginGesture();
    c.dispatch({ type: 'edit', edit: { type: 'setPieceName', id: 1, name: 'Davanti' }, gesture: g });
    c.dispatch({ type: 'endGesture', gesture: g });
    expect(c.getState()?.pieces.pieces[0]?.name).toBe('Davanti');
    c.dispatch({ type: 'edit', edit: { type: 'setPieceName', id: 1, name: 'x'.repeat(41) }, gesture: g });
    expect(events).toEqual(['invalidName']);
    expect(c.getState()?.pieces.pieces[0]?.name).toBe('Davanti');
    c.select({ type: 'piece', id: 2 });
    c.dispatch({ type: 'deleteSelection', gesture: c.beginGesture() });
    expect(c.getState()?.pieces.pieces.map((p) => p.id)).toEqual([1]);
  });
});

describe('selectChip', () => {
  it('selects the piece of a chip, once, and not during a gesture', () => {
    const c = new FakeClient();
    c.setPieces([piece(1, { type: 'ok' }), piece(2, { type: 'notDisk' })]);
    selectChip(c, 2, false);
    expect(c.dispatched).toContainEqual({ type: 'selectPiece', id: 2 });
    expect(c.getState()?.interaction.selection).toEqual({ type: 'piece', id: 2 });
    const sent = c.dispatched.length;
    selectChip(c, 2, true);
    expect(c.dispatched.length).toBe(sent);
    c.dispatch({ type: 'pointer', phase: 'down', xPx: 0, yPx: 0, role: 'tool', device: 'pen', gesture: c.beginGesture() });
    selectChip(c, 1, false);
    expect(c.dispatched.filter((d) => d.type === 'selectPiece')).toHaveLength(1);
  });
});

const render = (el: ReturnType<typeof createElement>) =>
  renderToStaticMarkup(createElement(CoreProvider, { client: new FakeClient(), children: el }));

describe('PieceChips', () => {
  it('highlights the selected piece and shows the status sentence', () => {
    const ps = [piece(1, { type: 'ok' }, { areaMm2: 50000 }), piece(2, { type: 'notDisk' })];
    const html = render(createElement(PieceChips, { pieces: ps, selection: { type: 'piece', id: 2 }, locked: false }));
    expect(html).toContain('data-testid="piece-2" data-status="notDisk" aria-current="true" data-selected="true"');
    expect(html).toContain('data-selected="false"');
    expect(html).toContain('500 cm²');
    expect(html).toContain(strings.pieceStatus.notDisk);
    expect(html).toContain('background:#e69f00');
  });

  it('locks the name fields during a gesture', () => {
    const html = render(createElement(PieceChips, { pieces: [piece(1, { type: 'ok' })], selection: null, locked: true }));
    expect(html).toContain('disabled=""');
  });
});

describe('line problems as buttons', () => {
  const w = lineWarnings([curve(5, null), curve(9, 'overlap')]);
  it('renders a button per warning, marks the selected one and honors the lock', () => {
    const html = renderToStaticMarkup(createElement(LineProblem, { warnings: w, selectedId: 9, locked: true }));
    expect(html).toContain('<button');
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain('disabled');
  });

  it('FakeClient selects a known curve and rejects an unknown one', () => {
    const c = new FakeClient();
    c.setLines({ curves: [curve(9, 'overlap')], symmetry: false });
    const events: string[] = [];
    c.onEvent((e) => events.push(e.type === 'commandRejected' ? e.reason : e.type));
    c.dispatch({ type: 'selectCurve', id: 9 });
    expect(c.getState()?.interaction.selection).toMatchObject({ type: 'curve', id: 9 });
    c.dispatch({ type: 'selectCurve', id: 77 });
    expect(events).toContain('unknownId');
  });
});
