import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import { DOUBLE_TAP_MS, EdgeGesture, hitOf, dragText } from '../input/tablePointer';
import { buildPiecePaths, edgeReadout, gatherChoice, gatherText, ratioText, refusalSentence, seamLabels, spreadHandles, statusLine, waveData, wheelName, askedText, degText, spreadRefusedOn } from './patternLogic';
import { PatternTable } from './PatternTable';

const html = (client: FakeClient): string => renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(PatternTable) }));

function open(): FakeClient {
  const client = new FakeClient();
  client.showSampleTable();
  client.dispatch({ type: 'setMode', mode: 'pattern' });
  return client;
}

const setSpread = (client: FakeClient, piece: number, curve: number, ratio: number | null) =>
  client.dispatch({ type: 'edit', edit: { type: 'setEdgeSpread', edge: { piece, curve }, ratio }, gesture: client.beginGesture() });

describe('the words of an opening', () => {
  it('writes the ratio with a comma, one decimal', () => {
    expect([1.6, 2, 1.05, 1.96, 4.18].map(ratioText)).toEqual(['1,6', '2,0', '1,05', '2,0', '4,2']);
  });
  it('names the turn of the garment, not of the piece, and only at a quarter, a half, three quarters, a whole', () => {
    expect([90, 180, 270, 360].map(wheelName)).toEqual(['un quarto di ruota', 'mezza ruota', 'tre quarti di ruota', 'ruota intera']);
    expect(wheelName(179.99)).toBe('mezza ruota');
    // The eighths of the piece are not names: there are only the degrees.
    expect([0, 45, 135, 225, 315, 70].map(wheelName)).toEqual([null, null, null, null, null, null]);
  });
  it('writes degrees whole, or with one decimal for a half', () => {
    expect([45, 44.998, 22.5, 22.49, 90].map(degText)).toEqual(['45', '45', '22,5', '22,5', '90']);
  });
  it('says what an opening that does not fit was asked', () => {
    expect(askedText({ type: 'ratio', ratio: 4.2 })).toBe('×4,2 · non entra');
    expect(askedText({ type: 'fan', deg: 90 })).toBe('a ventaglio di 90° · non entra');
  });
  it('says "arricciare" from ratio 1.1 and "molleggiare" under it', () => {
    expect(gatherText({ fromMm: 420, toMm: 280, ease: false })).toBe('arricciare da 420 a 280 mm');
    expect(gatherText({ fromMm: 281.4, toMm: 280, ease: true })).toBe('molleggiare da 281 a 280 mm');
    expect(gatherText({ fromMm: 308, toMm: 280, ease: false })).toBe('arricciare da 308 a 280 mm');
  });
});

describe('the readout of an edge that is opened', () => {
  it('has nothing at ×1, and ×r, the mm gained and the turn of the hem when opened', () => {
    const client = open();
    const sel = { type: 'edge', piece: 0, curve: 1 } as const;
    const text = () => {
      const pattern = client.getState()!.pattern;
      return edgeReadout(pattern, buildPiecePaths(pattern, client.getPatternGeometry()), sel);
    };
    expect(text()).not.toContain('aperto');
    setSpread(client, 0, 1, 2);
    // 265 mm of hem became 530: +265 mm, and ×2 is a fan of 90 degrees of the piece in the fake, four pieces of fabric: a whole wheel.
    expect(text()).toBe('Orlo · 53 cm · margine 3 cm · si apre di 26,5 cm (×2,0) · a ventaglio di 90° · ruota intera');
    setSpread(client, 0, 1, null);
    expect(text()).not.toContain('aperto');
  });
  it('is the number beside the finger while the handle is dragged, empty at ×1', () => {
    const client = open();
    const pieces = () => client.getState()!.pattern.pieces;
    expect(dragText(pieces(), { kind: 'spread', piece: 0, curve: 1 })).toBe('');
    setSpread(client, 0, 1, 2);
    expect(dragText(pieces(), { kind: 'spread', piece: 0, curve: 1 })).toBe('si apre di 26,5 cm (×2,0) · a ventaglio di 90° · ruota intera');
  });
  it('writes the gathering on a seam and on a free edge with "Arriccia"', () => {
    const client = open();
    setSpread(client, 0, 0, 1.5); // the waist is free
    expect(client.getState()!.pattern.pieces[0]!.edges.find((e) => e.curve === 0)!.gather).toBeNull();
    client.dispatch({ type: 'edit', edit: { type: 'setEdgeGathered', edge: { piece: 0, curve: 0 }, on: true }, gesture: client.beginGesture() });
    const waist = client.getState()!.pattern.pieces[0]!.edges.find((e) => e.curve === 0)!;
    expect(waist.gather).toEqual({ fromMm: waist.lenMm, toMm: waist.lenMm / 1.5, ease: false });
    const pattern = client.getState()!.pattern;
    const text = edgeReadout(pattern, buildPiecePaths(pattern, client.getPatternGeometry()), { type: 'edge', piece: 0, curve: 0 });
    expect(text).toMatch(/si apre di [\d,]+ cm \(×1,5\) · si arriccia da [\d,]+ a [\d,]+ cm$/);
  });
});

describe('the handles at the ends of the selected edge', () => {
  const client = open();
  const paths = buildPiecePaths(client.getState()!.pattern, client.getPatternGeometry());
  it('sit on the first and the last point of the edge, outside it along its course', () => {
    const [first, last] = spreadHandles(paths[0], 1);
    expect(first).toMatchObject({ piece: 0, curve: 1, end: 'first', at: [0, 590] });
    expect(last).toMatchObject({ piece: 0, curve: 1, end: 'last', at: [265, 600] });
    expect(first!.out[0]).toBeLessThan(-0.9);
    expect(last!.out[0]).toBeGreaterThan(0.9);
  });
  it('are none without an edge, for a piece that is being updated, and for a line that cannot be opened', () => {
    expect(spreadHandles(paths[0], null)).toEqual([]);
    expect(spreadHandles({ ...paths[0]!, stale: true }, 1)).toEqual([]);
    expect(spreadHandles(paths[0], 99)).toEqual([]);
  });
  it('are none on a line the core says cannot open (a seam of the piece with itself), unless an opening is asked of it (D119)', () => {
    const pattern = client.getState()!.pattern;
    const shut = (asked: { type: 'ratio'; ratio: number } | null) => ({
      pieces: pattern.pieces.map((p) => ({ ...p, edges: p.edges.map((e) => (e.curve === 1 ? { ...e, opens: false, asked } : e)) })),
    });
    const geometry = client.getPatternGeometry();
    expect(spreadHandles(buildPiecePaths(shut(null), geometry)[0], 1)).toEqual([]);
    // An opening asked already, refused: the handles stay, so a double tap takes it back to ×1.
    expect(spreadHandles(buildPiecePaths(shut({ type: 'ratio', ratio: 4.1 }), geometry)[0], 1)).toHaveLength(2);
  });
  it('are on the table only with an edge selected, and hit as "spread"', () => {
    const c = open();
    expect(html(c)).not.toContain('spread-handle');
    c.select({ type: 'edge', piece: 0, curve: 1 });
    const out = html(c);
    expect(out).toContain('data-testid="spread-handle-0-first"');
    expect(out).toContain('data-testid="spread-handle-0-last"');
    expect(out).not.toContain('data-testid="spread-handle-1-');
    c.select({ type: 'piece', id: 0 });
    expect(html(c)).not.toContain('spread-handle');
  });
  it('are read by hitOf as the target spread of the edge and its end', () => {
    const attrs = { 'data-hit': 'spread', 'data-piece-id': '3', 'data-curve': '7', 'data-end': 'last' };
    const part = { closest: () => part, getAttribute: (n: string) => (attrs as Record<string, string>)[n] ?? null };
    expect(hitOf(part as unknown as EventTarget)).toEqual({ target: { type: 'spread', edge: { piece: 3, curve: 7 }, end: 'last' }, grab: true });
  });
});

describe('the wavy edge', () => {
  it('keeps its ends and has a whole number of waves', () => {
    const g = new Float32Array([0, 0, 140, 0]);
    const d = waveData(g, 1);
    expect(d.startsWith('M0 0')).toBe(true);
    expect(d.endsWith('L140 0')).toBe(true);
    expect((d.match(/L/g) ?? []).length).toBe(8 * 8); // 140 px / 18 px: 8 waves of 8 steps
    expect(waveData(new Float32Array([0, 0]), 1)).toBe('');
  });
  it('has the same swing and length in pixels at any zoom', () => {
    const g = new Float32Array([0, 0, 1400, 0]);
    for (const scale of [0.1, 0.5, 2]) {
      const ys = [...waveData(g, scale).matchAll(/[ML][-\d.]+ ([-\d.]+)/g)].map((m) => Math.abs(Number(m[1])) * scale);
      expect(Math.max(...ys)).toBeGreaterThan(3.3);
      expect(Math.max(...ys)).toBeLessThan(3.7);
    }
    expect((waveData(g, 0.1).match(/L/g) ?? []).length).toBe(8 * 8);
  });
  it('is drawn on the table over a gathered stretch only', () => {
    const c = open();
    expect(html(c)).not.toContain('pt-gather');
    setSpread(c, 0, 0, 1.5);
    expect(html(c)).not.toContain('pt-gather');
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeGathered', edge: { piece: 0, curve: 0 }, on: true }, gesture: c.beginGesture() });
    expect(html(c)).toContain('data-testid="gather-0-3"');
  });
});

describe('the switch "Arriccia"', () => {
  it('is for a free edge that is opened, and tells whether it is on', () => {
    const c = open();
    c.select({ type: 'edge', piece: 0, curve: 0 });
    expect(html(c)).not.toContain('gather-switch');
    setSpread(c, 0, 0, 1.4);
    expect(html(c)).toMatch(/data-testid="gather-switch"[^>]*aria-checked="false"/);
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeGathered', edge: { piece: 0, curve: 0 }, on: true }, gesture: c.beginGesture() });
    expect(html(c)).toMatch(/data-testid="gather-switch"[^>]*aria-checked="true"/);
    expect(gatherChoice(c.getState()!.pattern, { type: 'edge', piece: 0, curve: 0 })).toEqual({ piece: 0, curve: 0, on: true });
    // A seam has no such switch: its gathering comes from the other side.
    expect(gatherChoice(c.getState()!.pattern, { type: 'edge', piece: 0, curve: 2 })).toBeNull();
  });
  it('stays at ×1 and on a refused edge while it is on, so it can be turned off', () => {
    const c = open();
    const sel = { type: 'edge', piece: 0, curve: 0 } as const;
    setSpread(c, 0, 0, 1.4);
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeGathered', edge: { piece: 0, curve: 0 }, on: true }, gesture: c.beginGesture() });
    setSpread(c, 0, 0, null);
    expect(gatherChoice(c.getState()!.pattern, sel)).toEqual({ piece: 0, curve: 0, on: true });
    setSpread(c, 0, 0, 5);
    expect(c.getState()!.pattern.pieces[0]!.edges.every((e) => e.spread === 1)).toBe(true);
    expect(gatherChoice(c.getState()!.pattern, sel)).toEqual({ piece: 0, curve: 0, on: true });
  });
});

describe('the letters of the seams of a gathered side', () => {
  it('say how long it is sewn, when the edge is long enough', () => {
    const c = open();
    setSpread(c, 0, 2, 1.5); // the side seam of the front, opened
    const pattern = c.getState()!.pattern;
    const paths = buildPiecePaths(pattern, c.getPatternGeometry());
    const labels = seamLabels(pattern.seams, paths, 1);
    const front = labels.find((l) => l.piece === 0)!;
    expect(front.gathered).toBe(true);
    expect(front.text).toMatch(/^A · arricciare da \d+ a \d+ mm$/);
    expect(labels.find((l) => l.piece === 1)!.gathered).toBe(false);
    // On a short edge only the letter.
    expect(seamLabels(pattern.seams, paths, 0.1).find((l) => l.piece === 0)!.text).toBe('A');
  });
});

describe('a refused opening', () => {
  it('tells the piece, and what to do: close it a little, or double tap to go back to ×1', () => {
    const c = open();
    setSpread(c, 0, 1, 5);
    const pattern = c.getState()!.pattern;
    expect(pattern.pieces[0]!.refused).toEqual({ type: 'spreadRefused', curve: 1, piece: 0, why: 'turn' });
    expect(pattern.pieces[0]!.edges.every((e) => e.spread === 1)).toBe(true);
    const s = statusLine(pattern.pieces, c.getState()!.pieces.pieces, null, pattern.seams, true);
    expect(s?.tone).toBe('warn');
    expect(s?.text).toBe(
      "Davanti: questa apertura non entra: è troppo larga per la lunghezza di questo pezzo. Richiudi un po' il bordo, oppure fai doppio tocco sulla maniglia per tornare a ×1.",
    );
  });
  it('keeps what was asked beside the finger and in the row of the edge: "×5,0 · non entra"', () => {
    const c = open();
    setSpread(c, 0, 1, 5);
    const pattern = c.getState()!.pattern;
    expect(spreadRefusedOn(pattern.pieces, 1)).toBe(true);
    expect(spreadRefusedOn(pattern.pieces, 0)).toBe(false);
    expect(dragText(pattern.pieces, { kind: 'spread', piece: 0, curve: 1 })).toBe('a ventaglio di 360° · non entra');
    const text = edgeReadout(pattern, buildPiecePaths(pattern, c.getPatternGeometry()), { type: 'edge', piece: 0, curve: 1 });
    expect(text).toMatch(/ · a ventaglio di 360° · non entra$/);
  });
  it('names another piece when it is the one that blocks', () => {
    const c = open();
    const pieces = c.getState()!.pieces.pieces;
    expect(refusalSentence({ type: 'spreadRefused', curve: 1, piece: 1, why: 'crossing' }, true, 0, pieces)).toContain('due parti di Dietro finirebbero una sull’altra');
    expect(refusalSentence({ type: 'spreadRefused', curve: 1, piece: 1, why: 'turn' }, true, 0, pieces)).toContain('troppo larga per la lunghezza di Dietro');
  });
  it('says why: overlapping only for a crossing, too wide for the length for a fan the piece cannot reach', () => {
    const turn = refusalSentence({ type: 'spreadRefused', curve: 1, piece: 0, why: 'turn' }, false, 0);
    expect(turn).toContain('troppo larga per la lunghezza di questo pezzo');
    expect(turn).not.toContain('finirebbero');
    expect(refusalSentence({ type: 'spreadRefused', curve: 1, piece: 0, why: 'crossing' }, false, 0)).toContain('due parti di questo pezzo finirebbero una sull’altra');
    const hinge = refusalSentence({ type: 'spreadRefused', curve: 1, piece: 0, why: 'hinge' }, false, 0);
    expect(hinge).toContain('non ha dove girare');
    expect(hinge).not.toContain('finirebbero');
    const self = refusalSentence({ type: 'spreadRefused', curve: 1, piece: 0, why: 'selfSeam' }, false, 0);
    expect(self).toContain('cucito con sé stesso');
    expect(self).not.toContain('pince');
  });
  it('goes away when the opening is closed again', () => {
    const c = open();
    setSpread(c, 0, 1, 5);
    setSpread(c, 0, 1, null);
    expect(c.getState()!.pattern.pieces[0]!.refused).toBeNull();
  });
});

describe('dragging a handle with the fake table', () => {
  function rig() {
    const client = open();
    client.select({ type: 'edge', piece: 0, curve: 1 });
    let t = 1000;
    const edge = new EdgeGesture(client, () => ({ scale: 1, x: 0, y: 0 }), () => {}, () => [0, 0], () => t);
    const hit = { target: { type: 'spread', edge: { piece: 0, curve: 1 }, end: 'last' }, grab: true } as const;
    const ratio = () => client.getState()!.pattern.pieces[0]!.edges[1]!.spread;
    return { client, edge, hit, ratio, advance: (ms: number) => (t += ms), at: (x: number, y: number) => ({ x, y }) };
  }
  it('opens the edge as the finger goes along it, and the whole drag goes to the core as spread pointer commands', () => {
    const { client, edge, hit, ratio, at } = rig();
    edge.start(hit, at(295, 630));
    edge.move(at(295 + 265 * 0.5, 630));
    client.runFrame();
    expect(ratio()).toBeGreaterThan(1.4);
    edge.end(at(295 + 265 * 0.5, 630));
    const sent = client.dispatched.filter((c) => c.type === 'patternPointer');
    expect(sent.map((c) => (c as { phase: string }).phase)).toEqual(['down', 'move', 'up']);
    expect(sent.every((c) => (c as { target: { type: string } }).target.type === 'spread')).toBe(true);
  });
  it('goes on writing the ratio past what the piece bears: the refusal appears and the value stays', () => {
    const { client, edge, hit, ratio, at } = rig();
    edge.start(hit, at(295, 630));
    edge.move(at(295 + 265 * 3, 630));
    client.runFrame();
    expect(client.getState()!.pattern.pieces[0]!.refused?.type).toBe('spreadRefused');
    expect(ratio()).toBe(1); // the table shows it closed
    expect(client.spreadRatio(0, 1)).toBeGreaterThan(3); // the document keeps it
    edge.end(at(295 + 265 * 3, 630));
  });
  it('a double tap on the handle closes the edge to ×1 in a step of its own; a tap, or two far apart, does not', () => {
    const { client, edge, hit, advance, at } = rig();
    setSpread(client, 0, 1, 1.6);
    const edits = () => client.dispatched.filter((c) => c.type === 'edit' && c.edit.type === 'setEdgeSpread').length;
    const before = edits();
    const tap = () => {
      edge.start(hit, at(295, 630));
      edge.end(at(295, 630));
    };
    tap();
    expect(edits()).toBe(before);
    advance(DOUBLE_TAP_MS + 100);
    tap();
    expect(edits()).toBe(before);
    advance(DOUBLE_TAP_MS - 150);
    tap();
    expect(edits()).toBe(before + 1);
    expect(client.spreadRatio(0, 1)).toBe(1);
    const last = client.dispatched.at(-1);
    expect(last).toMatchObject({ type: 'endGesture' });
    expect(client.dispatched.at(-2)).toMatchObject({ type: 'edit', edit: { type: 'setEdgeSpread', ratio: null } });
  });
  it('a drag that ends where it began is not a tap for the double tap', () => {
    const { client, edge, hit, advance, at } = rig();
    setSpread(client, 0, 1, 1.6);
    const before = client.dispatched.length;
    edge.start(hit, at(295, 630));
    edge.move(at(340, 630));
    edge.end(at(295, 630));
    advance(100);
    edge.start(hit, at(295, 630));
    edge.end(at(295, 630));
    expect(client.dispatched.slice(before).some((c) => c.type === 'edit')).toBe(false);
  });
  it('a cancel puts the ratio back', () => {
    const { client, edge, hit, ratio, at } = rig();
    setSpread(client, 0, 1, 1.2);
    edge.start(hit, at(295, 630));
    edge.move(at(400, 630));
    client.runFrame();
    expect(ratio()).toBeGreaterThan(1.2);
    edge.cancel();
    expect(ratio()).toBe(1.2);
  });
});
