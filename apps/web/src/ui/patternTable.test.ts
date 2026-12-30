import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { CoreProvider } from '../core/react';
import type { PatternPieceView, PieceView } from '../generated';
import { buildPiecePaths, createPathMemo, pathData, statusLine } from './patternLogic';
import { PatternTable } from './PatternTable';
import { strings } from '../strings';

const issueText = strings.table.issue;

const sample = sampleTable();

describe('piece paths', () => {
  it('builds one closed path per piece and one per edge', () => {
    const paths = buildPiecePaths(sample.pattern, sample.geometry);
    expect(paths).toHaveLength(2);
    const front = sample.pattern.pieces[0]!;
    expect(paths[0]!.outlineD.startsWith('M')).toBe(true);
    expect(paths[0]!.outlineD.endsWith('Z')).toBe(true);
    // Closed: the repeated last point is not written twice.
    expect(paths[0]!.outlineD.split('L')).toHaveLength(front.outline.count - 1);
    expect(paths[0]!.edges).toHaveLength(front.edges.length);
    expect(paths[0]!.edges.map((e) => e.kind)).toEqual(front.edges.map((e) => e.kind));
  });
  it('skips a piece not flattened yet and ignores a span out of the buffer', () => {
    const piece = { ...sample.pattern.pieces[0]!, outline: { offset: 0, count: 0 } };
    expect(buildPiecePaths({ pieces: [piece] }, sample.geometry)).toEqual([]);
    expect(pathData(new Float32Array(4), 0, 5)).toBe('');
  });
  it('rebuilds only when the revision or the buffer changes', () => {
    let calls = 0;
    const memo = createPathMemo((p, g) => {
      calls++;
      return buildPiecePaths(p, g);
    });
    const a = memo({ ...sample.pattern, revision: 1 }, sample.geometry);
    expect(memo({ ...sample.pattern, revision: 1 }, sample.geometry)).toBe(a);
    expect(calls).toBe(1);
    const b = memo({ ...sample.pattern, revision: 2 }, new Float32Array(sample.geometry));
    expect(b).not.toBe(a);
    expect(calls).toBe(2);
  });
  it('redraws 20 pieces of 500 points in well under 4 ms', () => {
    const n = 500;
    const geometry = new Float32Array(20 * n * 2);
    const pieces: PatternPieceView[] = [];
    for (let k = 0; k < 20; k++) {
      for (let i = 0; i < n; i++) {
        const a = (2 * Math.PI * i) / (n - 1);
        geometry[(k * n + i) * 2] = 100 + 100 * Math.cos(a);
        geometry[(k * n + i) * 2 + 1] = 100 + 150 * Math.sin(a);
      }
      const quarter = n / 4;
      pieces.push({
        id: k,
        atMm: [k * 220, 0],
        stale: false,
        issue: null,
        tightPct: 0,
        loosePct: 0,
        outline: { offset: k * n, count: n },
        edges: [0, 1, 2, 3].map((q) => ({
          curve: q,
          kind: 'free',
          span: { offset: k * n + q * quarter, count: q === 3 ? quarter : quarter + 1 },
          lenMm: 0,
          allowanceMm: 10,
          dropMm: 0,
          hem: false,
          centre: null,
          spread: 1,
          turnDeg: 0,
          gather: null,
          asked: null,
          gathered: false,
          wheelDeg: 0,
          opens: true,
        })),
        cutLine: { offset: 0, count: 0 },
        notches: { offset: 0, count: 0 },
        grain: { offset: 0, count: 0 },
        unfolded: { offset: 0, count: 0 },
        copies: 'one',
        refused: null,
      });
    }
    for (let i = 0; i < 20; i++) buildPiecePaths({ pieces }, geometry); // warm up the JIT
    const runs = 50;
    // Best of N: a loaded machine slows single runs, a regression slows all of them.
    let ms = Infinity;
    for (let i = 0; i < runs; i++) {
      const t0 = performance.now();
      buildPiecePaths({ pieces }, geometry);
      ms = Math.min(ms, performance.now() - t0);
    }
    console.log(`buildPiecePaths 20x500: ${ms.toFixed(2)} ms`);
    // The budget is for the machine of a user; a shared CI runner is about three times slower.
    expect(ms).toBeLessThan(process.env['CI'] ? 12 : 4);
  });
});

describe('status line', () => {
  const names: PieceView[] = [
    { id: 0, name: 'Davanti', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 1 },
    { id: 1, name: '', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 1 },
  ];
  const [front, back] = sample.pattern.pieces as [PatternPieceView, PatternPieceView];
  it('is silent when all is well', () => {
    expect(statusLine([{ ...front, tightPct: 0, loosePct: 0 }, { ...back, tightPct: 0, loosePct: 0 }], names, null)).toBeNull();
  });
  it('tells what to do about an issue, naming the piece', () => {
    const s = statusLine([front, { ...back, issue: 'flipped' }], names, null);
    expect(s).toEqual({ text: `Pezzo 2: ${issueText.flipped}.`, tone: 'warn' });
    expect(issueText.flipped).toContain('pince');
    expect(issueText.tight).toContain('pince');
  });
  it('puts the selected piece problem first', () => {
    const s = statusLine([{ ...front, issue: 'overlap' }, { ...back, issue: 'edgeOff' }], names, { type: 'piece', id: 1 });
    expect(s?.text).toContain(issueText.edgeOff);
  });
  it('says it is updating while a piece is stale', () => {
    expect(statusLine([{ ...front, stale: true }], names, null)?.tone).toBe('info');
  });
});

function html(client: FakeClient): string {
  return renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(PatternTable) }));
}

describe('PatternTable', () => {
  it('shows the hint on an empty table', () => {
    const client = new FakeClient();
    const out = html(client);
    expect(out).toContain('data-testid="pattern-hint"');
    expect(out).toContain('Crea un pezzo in Pezzi');
    expect(out).toContain('data-testid="pattern-ruler"');
  });
  it('draws the pieces of the sample table, the selected one marked', () => {
    const client = new FakeClient();
    client.showSampleTable();
    client.dispatch({ type: 'setMode', mode: 'pattern' });
    client.dispatch({ type: 'selectPiece', id: 1 });
    const out = html(client);
    expect(out).not.toContain('pattern-hint');
    expect(out).toContain('data-testid="table-piece-0"');
    expect(out).toMatch(/data-testid="table-piece-1"[^>]*data-selected="true"/);
    expect(out).toContain('Davanti');
    expect(out).toContain('--piece:#4e79a7');
  });
});
