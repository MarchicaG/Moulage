import { describe, expect, it, vi } from 'vitest';
import type { DocumentRefusal, Event, PrintWarning } from '../generated';
import { CENTRE_BACK, CENTRE_FRONT } from '../generated';
import { FAKE_BODY, FakeClient, printWarnings, readProject, sampleTable } from './fakeClient';

describe('FakeClient avatar', () => {
  it('reports a size table and the active size after applySize', () => {
    const c = new FakeClient();
    c.setAvatar({ sizes: [38, 40, 42], size: null });
    expect(c.getState()?.avatar.sizes).toEqual([38, 40, 42]);
    c.dispatch({ type: 'applySize', size: 40, gesture: c.beginGesture() });
    expect(c.getState()?.avatar.size).toBe(40);
  });

  it('takes an ease of 0 to 20 mm and refuses more, as the core does (M3-T31)', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    c.dispatch({ type: 'edit', edit: { type: 'setEase', mm: 20 }, gesture: null });
    expect(c.getState()?.avatar.easeMm).toBe(20);
    c.dispatch({ type: 'edit', edit: { type: 'setEase', mm: 35 }, gesture: null });
    expect(c.getState()?.avatar.easeMm).toBe(20);
    expect(events.at(-1)).toMatchObject({ type: 'commandRejected', reason: 'outOfRange' });
    // The bound is the one the core reports, not a copy (review M3-d-1, m7).
    expect(c.getState()?.avatar.easeMaxMm).toBe(20);
    c.setAvatar({ easeMaxMm: 40 });
    c.dispatch({ type: 'edit', edit: { type: 'setEase', mm: 35 }, gesture: null });
    expect(c.getState()?.avatar.easeMm).toBe(35);
  });

  it('remembers the lit measurement', () => {
    const c = new FakeClient();
    c.dispatch({ type: 'highlightMeasurement', key: 'bust' });
    expect(c.highlighted).toBe('bust');
    c.dispatch({ type: 'highlightMeasurement', key: null });
    expect(c.highlighted).toBeNull();
  });
});

describe('FakeClient pattern table', () => {
  it('starts with an empty table', () => {
    const c = new FakeClient();
    expect(c.getState()?.pattern).toEqual({ revision: 0, tableMm: [0, 0], pieces: [], seams: [], pages: null, fabric: null, sewing: [], closedAround: false });
    expect(c.getPatternGeometry().length).toBe(0);
  });

  it('serves two closed pieces whose spans follow the rules of the core', () => {
    const c = new FakeClient();
    c.showSampleTable();
    const state = c.getState();
    const g = c.getPatternGeometry();
    expect(state?.pattern.revision).toBe(1);
    const table = state?.pattern;
    if (table === undefined) throw new Error('no state');
    expect(table.pieces.map((p) => p.id)).toEqual(state?.pieces.pieces.map((p) => p.id));
    const point = (i: number): [number, number] => [g[2 * i] ?? NaN, g[2 * i + 1] ?? NaN];
    for (const piece of table.pieces) {
      const { offset, count } = piece.outline;
      expect(count).toBeGreaterThan(3);
      expect(2 * (offset + count)).toBeLessThanOrEqual(g.length);
      // Closed, and counterclockwise on the table (negative area with y downwards).
      expect(point(offset + count - 1)).toEqual(point(offset));
      let area = 0;
      for (let i = offset; i < offset + count - 1; i++) {
        const [x0, y0] = point(i);
        const [x1, y1] = point(i + 1);
        area += x0 * y1 - x1 * y0;
      }
      expect(area).toBeLessThan(0);
      // Inside the table, in the frame of the piece from its top left corner.
      let minX = Infinity;
      let minY = Infinity;
      for (let i = offset; i < offset + count; i++) {
        const [x, y] = point(i);
        minX = Math.min(minX, x);
        minY = Math.min(minY, y);
        expect(piece.atMm[0] + x).toBeLessThanOrEqual(table.tableMm[0]);
        expect(piece.atMm[1] + y).toBeLessThanOrEqual(table.tableMm[1]);
      }
      expect([minX, minY]).toEqual([0, 0]);
      // The stretches chain along the outline, sharing their ends.
      let at = offset;
      for (const edge of piece.edges) {
        expect(edge.span.offset).toBe(at);
        expect(edge.span.count).toBeGreaterThanOrEqual(2);
        expect(edge.lenMm).toBeGreaterThan(0);
        at = edge.span.offset + edge.span.count - 1;
      }
      expect(at).toBe(offset + count - 1);
    }
    // The side seam has the same length on both pieces.
    const seams = table.pieces.flatMap((p) => p.edges.filter((e) => e.kind === 'seam'));
    expect(seams).toHaveLength(2);
    expect(Math.abs((seams[0]?.lenMm ?? 0) - (seams[1]?.lenMm ?? -1))).toBeLessThan(1e-3);
  });

  it('has margins, a letter, notches and grain lines like the core will send', () => {
    const c = new FakeClient();
    c.showSampleTable();
    const table = c.getState()?.pattern;
    const g = c.getPatternGeometry();
    if (table === undefined) throw new Error('no state');
    const point = (i: number): [number, number] => [g[2 * i] ?? NaN, g[2 * i + 1] ?? NaN];
    for (const piece of table.pieces) {
      // The cut line: closed, around the outline, inside the table.
      const { offset, count } = piece.cutLine;
      expect(count).toBeGreaterThan(3);
      expect(point(offset + count - 1)).toEqual(point(offset));
      for (let i = offset; i < offset + count; i++) {
        const [x, y] = point(i);
        expect(piece.atMm[0] + x).toBeGreaterThanOrEqual(0);
        expect(piece.atMm[1] + y).toBeGreaterThanOrEqual(0);
        expect(piece.atMm[0] + x).toBeLessThanOrEqual(table.tableMm[0] + 1e-3);
        expect(piece.atMm[1] + y).toBeLessThanOrEqual(table.tableMm[1] + 1e-3);
      }
      expect(piece.notches.count % 2).toBe(0);
      expect(piece.notches.count).toBeGreaterThan(0);
      expect(piece.grain.count).toBe(2);
      expect(point(piece.grain.offset)[1]).toBeGreaterThan(point(piece.grain.offset + 1)[1]);
      for (const edge of piece.edges) expect(edge.allowanceMm).toBeGreaterThanOrEqual(10);
    }
    // One letter on the side seam, on both pieces, with as many notches.
    expect(table.seams).toHaveLength(1);
    const [seam] = table.seams;
    const sides = seam?.sides.map(({ piece, edge }) => table.pieces.find((p) => p.id === piece)?.edges[edge]);
    expect(sides?.every((e) => e?.kind === 'seam' && e.curve === 2)).toBe(true);
    expect(table.pieces[0]?.notches.count).toBe(table.pieces[1]?.notches.count);
    expect(table.pieces.map((p) => p.copies)).toEqual(['one', 'mirroredPair']);
  });

  it('echoes the edits of the edges and the gestures of the table', () => {
    const c = new FakeClient();
    c.showSampleTable();
    c.dispatch({ type: 'patternPointer', phase: 'down', gesture: 1, atMm: [300, 300], target: { type: 'margin', piece: 0, curve: 2 } });
    expect(c.getState()?.interaction.selection).toEqual({ type: 'edge', piece: 0, curve: 2 });
    expect(c.getState()?.interaction.gestureActive).toBe(true);
    c.dispatch({ type: 'patternPointer', phase: 'up', gesture: 1, atMm: [300, 300], target: { type: 'margin', piece: 0, curve: 2 } });
    expect(c.getState()?.interaction.gestureActive).toBe(false);
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeAllowance', edge: { piece: 0, curve: 2 }, mm: 22 }, gesture: 2 });
    const front = () => c.getState()?.pattern.pieces[0];
    expect(front()?.edges.find((e) => e.curve === 2)?.allowanceMm).toBe(22);
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeAllowance', edge: { piece: 0, curve: 2 }, mm: null }, gesture: 3 });
    expect(front()?.edges.find((e) => e.curve === 2)?.allowanceMm).toBe(10);
    c.dispatch({ type: 'edit', edit: { type: 'setCurveDrop', curve: 1, mm: 400 }, gesture: 4 });
    expect(c.getState()?.pattern.pieces.every((p) => p.edges.find((e) => e.curve === 1)?.dropMm === 400)).toBe(true);
    c.dispatch({ type: 'edit', edit: { type: 'setPieceCopies', id: 0, copies: 'mirroredPair' }, gesture: 5 });
    expect(front()?.copies).toBe('mirroredPair');
    expect(c.getState()?.pieces.pieces[0]?.copies).toBe('mirroredPair');
    c.dispatch({ type: 'patternPointer', phase: 'down', gesture: 6, atMm: [0, 0], target: { type: 'piece', piece: 1 } });
    c.dispatch({ type: 'patternPointer', phase: 'up', gesture: 6, atMm: [0, 0], target: { type: 'piece', piece: 1 } });
    expect(c.getState()?.interaction.selection).toEqual({ type: 'piece', id: 1 });
  });

  it('turns the mirror on and off and sets the kind of a centre edge, as the core does (M3-T11)', () => {
    const c = new FakeClient();
    expect(c.getState()?.lines.symmetry).toBe(false);
    c.showSampleTable();
    const rejected: Event[] = [];
    c.onEvent((e) => rejected.push(e));
    // Mirror off: no centre.
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind: 'seam' }, gesture: 1 });
    expect(rejected.at(-1)).toMatchObject({ type: 'commandRejected', reason: 'unknownId' });
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: true }, gesture: 2 });
    expect(c.getState()?.lines.symmetry).toBe(true);
    expect(c.getState()?.history.undoLabel).toEqual({ type: 'setSymmetry' });

    c.showMirroredSampleTable();
    const front = c.getState()?.pattern.pieces[0]?.edges.find((e) => e.curve === CENTRE_FRONT);
    const back = c.getState()?.pattern.pieces[1]?.edges.find((e) => e.curve === CENTRE_BACK);
    expect(front).toBeDefined();
    expect(back).toBeDefined();
    expect(c.getState()?.lines.curves.map((l) => l.id)).toEqual([0, 1, 2, 5]);
    expect(c.centreKind(0, CENTRE_FRONT)).toBe('fold');
    expect(c.centreKind(1, CENTRE_BACK, true)).toBe('seam');
    for (const kind of ['seam', 'open', 'fold'] as const) {
      c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind }, gesture: 3 });
      expect(c.centreKind(0, CENTRE_FRONT)).toBe(kind);
    }
    expect(c.getState()?.history.undoLabel).toEqual({ type: 'setCentre' });
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 1, curve: CENTRE_BACK }, kind: 'fold' }, gesture: 4 });
    expect(c.centreKind(1, CENTRE_BACK, true)).toBe('fold');
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 1, curve: CENTRE_BACK }, kind: null }, gesture: 5 });
    expect(c.centreKind(1, CENTRE_BACK, true)).toBe('seam');
    // Not a centre, or a piece that is not there.
    const before = rejected.length;
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: 2 }, kind: 'open' }, gesture: 6 });
    expect(rejected.at(-1)).toMatchObject({ reason: 'outOfRange' });
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 9, curve: CENTRE_BACK }, kind: 'open' }, gesture: 7 });
    expect(rejected.at(-1)).toMatchObject({ reason: 'unknownId' });
    expect(rejected.length).toBe(before + 2);
    c.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: 8 });
    expect(c.getState()?.lines.symmetry).toBe(false);
  });

  it('shows a table with the mirror: a piece on the fold, a centre sewn, one open (M3-T16)', () => {
    const c = new FakeClient();
    c.showMirroredSampleTable();
    const state = () => c.getState();
    const geometry = c.getPatternGeometry();
    const point = (i: number): [number, number] => [geometry[2 * i] ?? NaN, geometry[2 * i + 1] ?? NaN];
    const table = state()?.pattern;
    expect(table?.pieces.map((p) => p.id)).toEqual([0, 1, 2]);
    expect(state()?.pieces.pieces.map((p) => p.cut)).toEqual(['fold', 'pair', 'fold']);
    const [front, back, band] = table?.pieces ?? [];
    // The front: its centre on the fold, no margin, the other half beyond it, inside its frame.
    const fold = front?.edges.find((e) => e.kind === 'fold');
    expect(fold).toMatchObject({ curve: CENTRE_FRONT, centre: CENTRE_FRONT, allowanceMm: 0 });
    const x = point(fold?.span.offset ?? 0)[0];
    const other = Array.from({ length: front?.unfolded.count ?? 0 }, (_, k) => point((front?.unfolded.offset ?? 0) + k));
    expect(other.length).toBeGreaterThan(3);
    expect(other[0]?.[0]).toBe(x);
    expect(other.at(-1)?.[0]).toBe(x);
    expect(other.every(([px]) => px <= x && px >= 0)).toBe(true);
    // The back sewn to its copy: a seam of the piece with itself, the same edge on both sides.
    const sewn = back?.edges.findIndex((e) => e.kind === 'centreSeam') ?? -1;
    expect(back?.edges[sewn]).toMatchObject({ centre: CENTRE_BACK, allowanceMm: 10 });
    expect(back?.unfolded.count).toBe(0);
    expect(table?.seams.find((s) => s.label === 1)?.sides).toEqual([
      { piece: 1, edge: sewn },
      { piece: 1, edge: sewn },
    ]);
    // The waistband: on the fold in front, open behind.
    expect(band?.edges.map((e) => e.kind)).toEqual(['fold', 'free', 'centreOpen', 'free']);
    expect(c.centreKind(2, CENTRE_BACK, true)).toBe('open');

    // The front sewn: no other half, a margin, a seam with its copy, cut as a pair; back on the fold.
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind: 'seam' }, gesture: 1 });
    const sewnFront = state()?.pattern.pieces[0];
    expect(sewnFront?.edges[0]).toMatchObject({ kind: 'centreSeam', allowanceMm: 10 });
    expect(sewnFront?.unfolded.count).toBe(0);
    expect(state()?.pattern.seams.some((s) => s.sides[0].piece === 0 && s.sides[1].piece === 0)).toBe(true);
    expect(state()?.pieces.pieces[0]?.cut).toBe('pair');
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 0, curve: CENTRE_FRONT }, kind: null }, gesture: 2 });
    expect(state()?.pattern.pieces[0]?.edges[0]?.kind).toBe('fold');
    expect(state()?.pattern.pieces[0]?.unfolded.count).toBe(front?.unfolded.count);
    expect(state()?.pieces.pieces[0]?.cut).toBe('fold');
    // The centre back of the back open: no seam with the copy any more.
    c.dispatch({ type: 'edit', edit: { type: 'setEdgeCentre', edge: { piece: 1, curve: CENTRE_BACK }, kind: 'open' }, gesture: 3 });
    expect(state()?.pattern.pieces[1]?.edges[sewn]?.kind).toBe('centreOpen');
    expect(state()?.pattern.seams.some((s) => s.sides[0].piece === 1 && s.sides[1].piece === 1)).toBe(false);
  });

  it('gives a new buffer with a new revision', () => {
    const c = new FakeClient();
    c.showSampleTable();
    const first = c.getPatternGeometry();
    c.showSampleTable();
    expect(c.getState()?.pattern.revision).toBe(2);
    expect(c.getPatternGeometry()).not.toBe(first);
  });
});

describe('FakeClient print', () => {
  it('previews the sheets of the sample table in the pattern mode, and turns them off', () => {
    const c = new FakeClient();
    c.showSampleTable();
    c.dispatch({ type: 'previewPrint', paper: 'a4' });
    expect(c.getState()?.pattern.pages).toBeNull(); // not in the pattern mode
    c.dispatch({ type: 'setMode', mode: 'pattern' });
    c.dispatch({ type: 'previewPrint', paper: 'a4' });
    const pages = c.getState()?.pattern.pages;
    expect(pages?.paper).toBe('a4');
    expect(pages?.blocked).toBeNull();
    expect(pages?.pieces.map((p) => p.id)).toEqual([0, 1]);
    expect(pages?.sheets.length).toBeGreaterThan(1);
    for (const s of pages?.sheets ?? []) {
      expect(s.maxMm[0] - s.minMm[0]).toBe(194);
      expect(s.maxMm[1] - s.minMm[1]).toBe(281);
    }
    c.dispatch({ type: 'previewPrint', paper: 'a0' });
    expect(c.getState()?.pattern.pages?.sheets).toHaveLength(1);
    c.dispatch({ type: 'previewPrint', paper: null });
    expect(c.getState()?.pattern.pages).toBeNull();
    c.dispatch({ type: 'previewPrint', paper: 'a4' });
    c.dispatch({ type: 'setMode', mode: 'body' });
    expect(c.getState()?.pattern.pages).toBeNull();
  });

  it('exports a small PDF once, or says why it cannot', () => {
    const c = new FakeClient();
    const events: unknown[] = [];
    c.onEvent((e) => events.push(e));
    c.dispatch({ type: 'exportPdf', paper: 'a4', title: null });
    expect(events.at(-1)).toEqual({ type: 'commandRejected', reason: 'notPrintable', detail: '', print: { type: 'noPieces' } });
    expect(c.takeExport()).toHaveLength(0);

    c.showSampleTable();
    c.setAvatar({ size: 44 });
    c.dispatch({ type: 'exportPdf', paper: 'a4', title: 'Gonna' });
    const ready = events.at(-1) as { type: string; bytes: number; pages: number; paper: string; size: number | null };
    expect(ready.type).toBe('exportReady');
    expect(ready.paper).toBe('a4');
    expect(ready.size).toBe(44);
    const bytes = c.takeExport();
    expect(bytes.length).toBe(ready.bytes);
    const text = new TextDecoder().decode(bytes);
    expect(text.startsWith('%PDF-')).toBe(true);
    expect(text.match(/\/Type \/Page /g)).toHaveLength(ready.pages);
    expect(c.takeExport()).toHaveLength(0);
  });

  it('lists what is open on the table with the preview and the PDF, as the core does', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    const sample = sampleTable();
    expect(printWarnings(sample.pattern)).toEqual([]);
    // The back pulls by 18%, the front is a note, the side seam differs by 3.5 mm.
    const pieces = sample.pattern.pieces.map((p) =>
      p.id === 1 ? { ...p, issue: 'tight' as const, tightPct: 18 } : { ...p, issue: 'snug' as const, tightPct: 6 },
    );
    const seams = sample.pattern.seams.map((s) => ({ ...s, diffMm: 3.5 }));
    c.setPattern({ ...sample.pattern, pieces, seams }, sample.geometry);
    c.dispatch({ type: 'setMode', mode: 'pattern' });
    c.dispatch({ type: 'previewPrint', paper: 'a4' });
    const warnings: PrintWarning[] = [
      { type: 'tight', piece: 1, pct: 18 },
      { type: 'seamOff', label: 0, pieces: [1, 0], diffMm: 3.5 },
      { type: 'snug', piece: 0, pct: 6 },
    ];
    expect(c.getState()?.pattern.pages?.warnings).toEqual(warnings);
    c.dispatch({ type: 'exportPdf', paper: 'a4', title: null });
    const ready = events.at(-1);
    expect(ready?.type === 'exportReady' && ready.warnings).toEqual(warnings);
  });
});

describe('FakeClient project file', () => {
  const refusal = (events: Event[]) => {
    const e = events.at(-1);
    return e?.type === 'commandRejected' && e.reason === 'invalidDocument' ? e.document : undefined;
  };

  it('saves the envelope once and opens it again', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    expect(c.getState()?.history).toMatchObject({ step: 0, loaded: 0 });
    c.dispatch({ type: 'loadDocument', json: JSON.stringify({ avatar: { base: 1 }, lines: { nodes: [] } }) });
    expect(c.getState()?.history.undoLabel).toEqual({ type: 'loadDocument' });
    // As the core: the load is a new step, and the document shown comes from it (M5-2, N2).
    const { step, loaded } = c.getState()!.history;
    expect(step).toBeGreaterThan(0);
    expect(loaded).toBe(step);
    c.dispatch({ type: 'saveDocument' });
    const ready = events.at(-1);
    const json = c.takeDocument();
    expect(ready).toEqual({ type: 'documentReady', bytes: new TextEncoder().encode(json).length });
    expect(c.takeDocument()).toBe('');
    const file = JSON.parse(json) as Record<string, unknown>;
    expect(file).toEqual({ format: 'moulage-project', schema: 1, body: FAKE_BODY, document: { avatar: { base: 1 }, lines: { nodes: [] } } });
    c.dispatch({ type: 'loadDocument', json });
    expect(refusal(events)).toBeUndefined();
  });

  it('refuses with the reason of the core', () => {
    const c = new FakeClient();
    const events: Event[] = [];
    c.onEvent((e) => events.push(e));
    const file = (change: Record<string, unknown>) =>
      JSON.stringify({ format: 'moulage-project', schema: 1, body: FAKE_BODY, document: { avatar: { base: 1 } }, ...change });
    const cases: [string, DocumentRefusal][] = [
      ['%PDF-1.7', { type: 'notAProject' }],
      ['[1]', { type: 'notAProject' }],
      ['{"name":"gonna"}', { type: 'notAProject' }],
      [file({ format: 'other' }), { type: 'notAProject' }],
      [file({ schema: 2 }), { type: 'newer', schema: 2 }],
      [file({ schema: '1' }), { type: 'invalid' }],
      [file({ body: { base: 1, topology: '0000000000000000' } }), { type: 'otherBody' }],
      [file({ body: { base: 2, topology: FAKE_BODY.topology } }), { type: 'otherBody' }],
      ['{"avatar":{"base":7}}', { type: 'otherBody' }],
      [file({ document: null }), { type: 'invalid' }],
    ];
    for (const [json, why] of cases) {
      c.dispatch({ type: 'loadDocument', json });
      expect(refusal(events), json).toEqual(why);
      expect(readProject(json)).toEqual({ refusal: why });
    }
    expect(c.getState()?.history.canUndo).toBe(false);
  });
});

describe('FakeClient worn (M4-T03)', () => {
  it('starts off and steps preparing -> falling -> still on advanceDrape', () => {
    const c = new FakeClient();
    expect(c.getState()?.drape.state).toEqual({ type: 'off' });
    c.dispatch({ type: 'setWorn', on: true });
    expect(c.getState()?.drape.state).toEqual({ type: 'preparing' });
    c.advanceDrape();
    expect(c.getState()?.drape.state).toEqual({ type: 'falling' });
    c.advanceDrape();
    expect(c.getState()?.drape.state).toEqual({ type: 'still' });
    c.advanceDrape();
    expect(c.getState()?.drape.state).toEqual({ type: 'still' });
    c.dispatch({ type: 'redrape' });
    expect(c.getState()?.drape.state).toEqual({ type: 'preparing' });
    c.dispatch({ type: 'setWorn', on: false });
    expect(c.getState()?.drape.state).toEqual({ type: 'off' });
    c.dispatch({ type: 'redrape' });
    expect(c.getState()?.drape.state).toEqual({ type: 'off' });
  });

  it('puts a garment that blew up on again with redrape, not one that cannot be worn', () => {
    const c = new FakeClient();
    c.dispatch({ type: 'setWorn', on: true });
    c.advanceDrape();
    c.loseDrape('unstable');
    expect(c.getState()?.drape.state).toEqual({ type: 'unavailable', reason: 'unstable' });
    c.dispatch({ type: 'redrape' });
    expect(c.getState()?.drape.state).toEqual({ type: 'preparing' });
    c.loseDrape('notSewn');
    c.dispatch({ type: 'redrape' });
    expect(c.getState()?.drape.state).toEqual({ type: 'unavailable', reason: 'notSewn' });
  });

  it('goes on by itself with drapeTiming', () => {
    vi.useFakeTimers();
    try {
      const c = new FakeClient();
      c.drapeTiming = { preparingMs: 100, fallingMs: 200 };
      c.dispatch({ type: 'setWorn', on: true });
      vi.advanceTimersByTime(100);
      expect(c.getState()?.drape.state).toEqual({ type: 'falling' });
      vi.advanceTimersByTime(200);
      expect(c.getState()?.drape.state).toEqual({ type: 'still' });
    } finally {
      vi.useRealTimers();
    }
  });

  it('says why when the garment cannot be worn', () => {
    const c = new FakeClient();
    c.wornUnavailable = 'deviceLimits';
    c.dispatch({ type: 'setWorn', on: true });
    expect(c.getState()?.drape.state).toEqual({ type: 'unavailable', reason: 'deviceLimits' });
    c.wornUnavailable = null;
    c.dispatch({ type: 'setWorn', on: true });
    c.loseDrape('deviceLost');
    expect(c.getState()?.drape.state).toEqual({ type: 'unavailable', reason: 'deviceLost' });
  });
});
