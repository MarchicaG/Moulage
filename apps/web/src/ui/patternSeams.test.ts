import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { SeamView } from '../generated';
import { buildPiecePaths, edgeReadout, letterOf, litEdges, mmText, namePlace, nameSize, seamLabels, statusLine } from './patternLogic';
import { LegendList, PatternTable } from './PatternTable';
import { PiecesBar, toggleCopies } from './PiecesBar';
import { strings } from '../strings';

const refusalText = strings.table.refusal;

const sample = sampleTable();
const paths = buildPiecePaths(sample.pattern, sample.geometry);
const names = sample.pieces;
const off = (mm: number | null): SeamView[] => sample.pattern.seams.map((s) => ({ ...s, diffMm: mm }));

describe('the place of a name', () => {
  // A triangle with the point on top: 0 wide at y 0, 200 at y 200.
  const cone = { outlineD: 'M100 0L200 200L0 200Z', nameAt: [100, 40], centre: [100, 100], sizeMm: [200, 200] } as const;
  it('goes down to where the outline is wide enough, and stays when it already is', () => {
    const [x, y] = namePlace(cone, 90, 10);
    expect(y).toBeGreaterThan(95);
    expect(x).toBeCloseTo(100);
    expect(namePlace(cone, 20, 10)).toEqual([100, 40]);
  });
  it('takes the widest height when it fits nowhere', () => {
    expect(namePlace(cone, 500, 10)[1]).toBeGreaterThan(170);
  });
});

describe('letters of the seams', () => {
  it('count A to Z and go on with AA', () => {
    expect([0, 1, 25, 26, 27, 51, 52].map(letterOf)).toEqual(['A', 'B', 'Z', 'AA', 'AB', 'AZ', 'BA']);
  });
  it('write the same letter on both edges of a seam, inside the piece', () => {
    const labels = seamLabels(sample.pattern.seams, paths, 1);
    expect(labels.map((l) => [l.piece, l.letter]).sort()).toEqual([
      [0, 'A'],
      [1, 'A'],
    ]);
    // Beside the contour, towards the inside: the front's side seam has the piece on its left.
    const front = labels.find((l) => l.piece === 0)!;
    expect(front.anchor).toBe('end');
    expect(front.dx).toBeLessThan(0);
    const back = labels.find((l) => l.piece === 1)!;
    expect(back.anchor).toBe('start');
    expect(back.dx).toBeGreaterThan(0);
  });
  it('shrink on a short edge and vanish on a very short one', () => {
    const long = seamLabels(sample.pattern.seams, paths, 1)[0]!;
    expect(long.size).toBe(13);
    expect(seamLabels(sample.pattern.seams, paths, 0.07)[0]?.size).toBe(12); // 600 mm at 0.07 = 42 px
    expect(seamLabels(sample.pattern.seams, paths, 0.03)).toEqual([]); // 18 px
  });
  it('a dart has a small letter on each lip', () => {
    const dart: SeamView[] = [{ label: 1, kind: 'dart', sides: [{ piece: 0, edge: 2 }, { piece: 0, edge: 0 }], diffMm: null, sewnMm: [0, 0] }];
    const labels = seamLabels(dart, paths, 1);
    expect(labels.map((l) => [l.letter, l.size])).toEqual([['B', 12], ['B', 12]]);
  });
  it('write the difference next to the letter only on a long edge, and mark it off', () => {
    const labels = seamLabels(off(3.24), paths, 1);
    expect(labels.every((l) => l.off && l.text === 'A · 3,2 mm')).toBe(true);
    const small = seamLabels(off(3.24), paths, 0.15); // 90 px: the letter alone
    expect(small.every((l) => l.off && l.text === 'A')).toBe(true);
    expect(seamLabels(off(null), paths, 1).some((l) => l.off || l.text !== 'A')).toBe(false);
  });
});

describe('the difference of a seam', () => {
  it('writes millimetres for a sentence', () => {
    expect([0.6, 3.24, 3, 9.96, 12.4, -7.5].map(mmText)).toEqual(['0,6', '3,2', '3', '10', '12', '7,5']);
  });
  it('tells what to do in the status line, as a warning, when the sides differ', () => {
    const s = statusLine(sample.pattern.pieces, names, null, off(4.5));
    expect(s).toEqual({ text: 'Questi due bordi differiscono di 4,5 mm: sposta la linea o aggiungi una pince.', tone: 'warn' });
  });
  it('is silent when the core gives no difference (under its threshold), and after a real issue', () => {
    expect(statusLine(sample.pattern.pieces.map((p) => ({ ...p, tightPct: 0, loosePct: 0 })), names, null, off(null))).toBeNull();
    expect(statusLine(sample.pattern.pieces.map((p, i) => (i === 0 ? { ...p, issue: 'flipped' as const } : p)), names, null, off(4.5))?.text).toContain('si ripiega');
  });
});

describe('the readout of an edge', () => {
  const pattern = sample.pattern;
  it('names a seam by its letter, with its length and margin', () => {
    expect(edgeReadout(pattern, paths, { type: 'edge', piece: 0, curve: 2 })).toMatch(/^Cucitura A · 5\d(,\d)? cm · margine 1,5 cm$/);
  });
  it('names the hem and says how much it was lengthened', () => {
    expect(edgeReadout(pattern, paths, { type: 'edge', piece: 0, curve: 1 })).toMatch(/^Orlo · 26(,\d)? cm · margine 3 cm$/);
    const dropped = { ...pattern, pieces: pattern.pieces.map((p) => ({ ...p, edges: p.edges.map((e) => (e.curve === 1 ? { ...e, dropMm: 40 } : e)) })) };
    expect(edgeReadout(dropped, paths, { type: 'edge', piece: 0, curve: 1 })).toMatch(/margine 3 cm · allungato di 4 cm$/);
  });
  it('shows the letters of every stretch of the selected line, not only the first', () => {
    const seam = (label: number, edge: number): SeamView => ({ ...pattern.seams[0]!, label, diffMm: null, sides: [{ piece: 0, edge }, { piece: 1, edge }] });
    const edges = pattern.pieces[0]!.edges;
    const idx = edges.findIndex((e) => e.curve === 2);
    const two = { ...pattern, seams: [seam(2, idx)] };
    // One stretch of the line is the seam C; a second stretch of the same line is the seam D.
    const withSecond = {
      ...two,
      pieces: pattern.pieces.map((p, i) => (i === 0 ? { ...p, edges: [...p.edges, { ...p.edges[idx]!, lenMm: 100 }] } : p)),
      seams: [seam(2, idx), seam(3, edges.length)],
    };
    expect(edgeReadout(withSecond, paths, { type: 'edge', piece: 0, curve: 2 })).toMatch(/^Cuciture C\+D · [\d,]+ cm/);
  });
  it('calls an edge with nothing sewn to it free, and says nothing without an edge', () => {
    expect(edgeReadout(pattern, paths, { type: 'edge', piece: 0, curve: 3 })).toMatch(/^Bordo libero · /);
    expect(edgeReadout(pattern, paths, { type: 'piece', id: 0 })).toBeNull();
    expect(edgeReadout(pattern, paths, null)).toBeNull();
  });
});

describe('the companion of a selected edge', () => {
  it('lights the stretch of the selected line and the one sewn to it on the other piece', () => {
    // The side of the front (curve 2) is edge 2 of the front and edge 0 of the back (seam A).
    expect([...litEdges(sample.pattern, { type: 'edge', piece: 0, curve: 2 })]).toEqual([
      [0, [2]],
      [1, [0]],
    ]);
    // A free edge has no companion.
    expect([...litEdges(sample.pattern, { type: 'edge', piece: 0, curve: 1 })]).toEqual([[0, [1]]]);
    expect(litEdges(sample.pattern, { type: 'piece', id: 0 }).size).toBe(0);
    expect(litEdges(null, null).size).toBe(0);
  });
});

describe('what the core could not do', () => {
  const refused = sample.pattern.pieces.map((p, i) => (i === 0 ? { ...p, refused: { type: 'hemCrossing' as const, curve: 1, piece: p.id } } : p));
  it('comes first in the status line, and says why the hem stops while it is dragged', () => {
    const rest = statusLine(refused, names, null, sample.pattern.seams);
    expect(rest).toEqual({ text: `Davanti: ${refusalText.hemCrossing}.`, tone: 'warn' });
    const dragging = statusLine(refused, names, null, sample.pattern.seams, true);
    expect(dragging?.text).toBe(`Davanti: ${refusalText.hemHeld}.`);
    // Dragged up out of a drop that does not fit: it is getting shorter, and how long it is now.
    const shorter = statusLine(refused, names, null, sample.pattern.seams, true, { curve: 1, mm: 650 });
    expect(shorter?.text).toBe('Davanti: stai accorciando l\'orlo: a +650 mm non entra ancora, continua in su.');
    expect(statusLine(refused, names, null, sample.pattern.seams, true, { curve: 2, mm: 650 })?.text).toBe(`Davanti: ${refusalText.hemHeld}.`);
    // The piece that stops the hem is named when it is another one.
    const other = refused.map((p, i) => (i === 0 ? { ...p, refused: { type: 'hemCrossing' as const, curve: 1, piece: 1 } } : p));
    expect(statusLine(other, names, null)?.text).toContain('i bordi di Dietro si incrocerebbero');
    const cut = sample.pattern.pieces.map((p, i) => (i === 1 ? { ...p, refused: { type: 'cutPinched' as const } } : p));
    expect(statusLine(cut, names, null)?.text).toBe(`Dietro: ${refusalText.cutPinched}.`);
  });
});

describe('the paths of a piece', () => {
  it('carry the cut line, the notches, the grain line with its arrowheads and the hem', () => {
    const front = paths[0]!;
    expect(front.cutD.startsWith('M')).toBe(true);
    expect(front.notchD.match(/M/g)?.length).toBe(sample.pattern.pieces[0]!.notches.count / 2);
    expect(front.grain?.d.match(/Z/g)).toHaveLength(2);
    expect(front.grain?.lenMm).toBeCloseTo(440, 0);
    // The hem the core marks (curve 1), not the waist or the centre line.
    expect(front.edges[front.hem ?? -1]?.curve).toBe(1);
    expect(paths[1]!.edges[paths[1]!.hem ?? -1]?.curve).toBe(1);
  });
  it('have no cut line, no notches and no grain until the core sends them', () => {
    const bare = sample.pattern.pieces.map((p) => ({ ...p, cutLine: { offset: 0, count: 0 }, notches: { offset: 0, count: 0 }, grain: { offset: 0, count: 0 } }));
    const [piece] = buildPiecePaths({ pieces: bare }, sample.geometry);
    expect([piece?.cutD, piece?.notchD, piece?.grain]).toEqual(['', '', null]);
  });
  it('write the name smaller to fit the piece, and not at all if it cannot be read', () => {
    expect(nameSize(7, 265, 1)).toBe(13);
    expect(nameSize(7, 150, 0.4)).toBeLessThan(13);
    expect(nameSize(7, 150, 0.4)).toBeGreaterThanOrEqual(12);
    expect(nameSize(7, 100, 0.4)).toBeNull(); // would be 8 px: no text under 12
    expect(nameSize(11, 50, 0.4)).toBeNull();
  });
});

function html(client: FakeClient, node = PatternTable): string {
  return renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(node) }));
}

describe('the table with the sample skirt', () => {
  const client = new FakeClient();
  client.showSampleTable();
  client.dispatch({ type: 'setMode', mode: 'pattern' });
  it('draws the cut line, the seam line, the notches, the grain line and the bands of the margins', () => {
    const out = html(client);
    expect(out).toContain('data-testid="cut-0"');
    expect(out).toContain('class="pt-notch"');
    expect(out).toContain('class="pt-grain"');
    expect(out).toContain('data-testid="margin-0-2"');
    expect(out).toContain('data-hit="margin"');
    expect(out).toContain('data-testid="edge-0-1"');
    expect(out).toContain('data-testid="hem-handle-0"');
  });
  it('marks the piece cut as a pair with × 2 and the grain with its word', () => {
    const out = html(client);
    expect(out).toMatch(/data-testid="table-name-1"[^>]*>Dietro × 2</);
    expect(out).toContain('data-testid="table-name-0"');
  });
  it('has the legend with cut, seam, dart and notch', () => {
    expect(html(client)).toContain('data-testid="pattern-legend-toggle"');
    const out = renderToStaticMarkup(createElement(LegendList));
    for (const word of ['Taglio', 'Cucitura', 'Pince', 'Tacca']) expect(out).toContain(`</svg>${word}</li>`);
  });
});

describe('the switch of the copies', () => {
  it('is in the bar of the selected piece, and toggles setPieceCopies in its own gesture', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.dispatch({ type: 'selectPiece', id: 0 });
    expect(html(client, PiecesBar)).toContain('Tagliare 2, uno in specchio');
    expect(html(client, PiecesBar)).toMatch(/data-testid="copies-switch"[^>]*aria-checked="false"/);
    toggleCopies(client, 0);
    expect(client.getState()?.pieces.pieces[0]?.copies).toBe('mirroredPair');
    const edits = client.dispatched.filter((c) => c.type === 'edit');
    expect(edits.at(-1)).toMatchObject({ edit: { type: 'setPieceCopies', id: 0, copies: 'mirroredPair' } });
    toggleCopies(client, 0);
    expect(client.getState()?.pieces.pieces[0]?.copies).toBe('one');
  });
  it('waits for the end of a gesture', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.setInteraction({ gestureActive: true });
    toggleCopies(client, 0);
    expect(client.getState()?.pieces.pieces[0]?.copies).toBe('one'); // not changed
    expect(client.dispatched.some((c) => c.type === 'edit')).toBe(false);
  });
  it('is in the row over the table when a piece or an edge is selected, with the edge readout', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.dispatch({ type: 'setMode', mode: 'pattern' });
    expect(html(client)).not.toContain('copies-switch');
    client.select({ type: 'edge', piece: 0, curve: 2 });
    const out = html(client);
    expect(out).toContain('copies-switch');
    expect(out).toContain('Cucitura A · ');
    expect(out).toMatch(/data-testid="margin-0-2"[^>]*data-active="true"/);
  });
});
