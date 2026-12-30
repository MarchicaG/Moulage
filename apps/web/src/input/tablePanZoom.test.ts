import { describe, expect, it } from 'vitest';
import { fitSheets, fitView, followPiece, paperRect, MAX_SCALE, MIN_SCALE, panBy, rulerFor, TablePointerController, toScreen, wheelFactor, zoomAt, type TableView } from './tablePanZoom';
import { toMm } from './tablePointer';

describe('table view', () => {
  it('follows a piece that the table lays out elsewhere', () => {
    const v: TableView = { scale: 3, x: 20, y: -600 };
    const after = followPiece(v, [10, 800], [900, 10]);
    expect(after.scale).toBe(3);
    expect(900 * after.scale + after.x).toBe(10 * v.scale + v.x);
    expect(10 * after.scale + after.y).toBe(800 * v.scale + v.y);
  });

  it('fits the whole table, centred', () => {
    const v = fitView([600, 400], 800, 600);
    const [x0, y0] = toScreen(v, 0, 0);
    const [x1, y1] = toScreen(v, 600, 400);
    expect(x0).toBeGreaterThanOrEqual(0);
    expect(y0).toBeGreaterThanOrEqual(0);
    expect(x1).toBeLessThanOrEqual(800);
    expect(y1).toBeLessThanOrEqual(600);
    expect(x0 + x1).toBeCloseTo(800);
    expect(y0 + y1).toBeCloseTo(600);
  });
  it('fits between the controls of the panel', () => {
    const v = fitView([600, 400], 400, 300, { top: 60, bottom: 56 });
    const [, y0] = toScreen(v, 0, 0);
    const [, y1] = toScreen(v, 600, 400);
    expect(y0).toBeGreaterThanOrEqual(60);
    expect(y1).toBeLessThanOrEqual(300 - 56);
    // On a panel too small for the controls the table keeps half of it.
    const small = fitView([600, 400], 400, 100, { top: 60, bottom: 56 });
    expect(toScreen(small, 600, 400)[1] - toScreen(small, 0, 0)[1]).toBeGreaterThan(0);
  });
  it('lays a tall column of sheets on its side in a low panel, and shows a square of them as it is', () => {
    const insets = { top: 8, bottom: 60 };
    const [w, h] = [562, 4075];
    const lying = fitSheets([w, h], 629, 235, insets);
    expect(lying.turned).toBe(true);
    expect(lying.scale).toBeGreaterThan(3 * fitView([w, h], 629, 235, insets).scale);
    // The top is on the left, the first column below: all of it between the controls.
    const [left, bottom] = toScreen(lying, 0, 0);
    const [right, top] = toScreen(lying, w, h);
    expect(left).toBeGreaterThan(0);
    expect(right).toBeLessThan(629);
    expect(left).toBeLessThan(right);
    expect(top).toBeGreaterThanOrEqual(8);
    expect(bottom).toBeLessThanOrEqual(235 - 60);
    // The point under the finger is the same one, also after a pan and a zoom.
    const near = zoomAt(panBy(lying, 12, -7), 3, 200, 90);
    const [x, y] = toScreen(near, 100, 900);
    const mm = toMm(near, { x, y });
    expect(mm[0]).toBeCloseTo(100);
    expect(mm[1]).toBeCloseTo(900);
    expect(fitSheets([1000, 900], 629, 235, insets).turned).toBeUndefined();
  });
  it('survives a zero size', () => {
    expect(fitView([0, 0], 0, 0).scale).toBe(1);
  });
  it('zooms keeping the point under the cursor fixed', () => {
    const v: TableView = { scale: 1, x: 10, y: 20 };
    const z = zoomAt(v, 2, 110, 220);
    const before = [(110 - v.x) / v.scale, (220 - v.y) / v.scale];
    const after = [(110 - z.x) / z.scale, (220 - z.y) / z.scale];
    expect(after[0]).toBeCloseTo(before[0]!);
    expect(after[1]).toBeCloseTo(before[1]!);
    expect(z.scale).toBe(2);
  });
  it('limits the scale', () => {
    expect(zoomAt({ scale: 1, x: 0, y: 0 }, 1e6, 0, 0).scale).toBe(MAX_SCALE);
    expect(zoomAt({ scale: 1, x: 0, y: 0 }, 1e-6, 0, 0).scale).toBe(MIN_SCALE);
  });
  it('pans', () => {
    expect(panBy({ scale: 2, x: 1, y: 2 }, 5, -3)).toEqual({ scale: 2, x: 6, y: -1 });
  });
  it('wheel up zooms in, down zooms out', () => {
    expect(wheelFactor(-100)).toBeGreaterThan(1);
    expect(wheelFactor(100)).toBeLessThan(1);
  });
  it('picks a round ruler of a readable length', () => {
    for (const scale of [0.1, 0.3, 0.5, 1, 2.7, 8]) {
      const r = rulerFor(scale);
      expect(r.px).toBeGreaterThanOrEqual(50);
      expect(r.px).toBeLessThanOrEqual(150);
      expect(r.px).toBeCloseTo(r.mm * scale);
    }
    expect(rulerFor(1).label).toBe('5 cm');
    expect(rulerFor(5).label).toBe('1 cm');
  });
});

/** A fake element and events: enough for the controller. */
function rig() {
  const view = { v: { scale: 1, x: 0, y: 0 } as TableView };
  const taps: (number | null)[] = [];
  const pieceOf = (t: unknown): number | null => (t as { piece?: number } | null)?.piece ?? null;
  const controller = new TablePointerController({
    getView: () => view.v,
    setView: (v) => (view.v = v),
    tap: (hit) => taps.push(hit.target.type === 'piece' ? hit.target.piece : null),
    hitAt: (t) => {
      const piece = pieceOf(t);
      return { target: piece === null ? { type: 'none' } : { type: 'piece', piece }, grab: false };
    },
  });
  const el = { getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {}, releasePointerCapture() {} } as unknown as Element;
  const ev = (id: number, x: number, y: number, piece?: number) => ({ pointerId: id, clientX: x, clientY: y, target: { piece } }) as unknown as PointerEvent;
  return { view, taps, controller, el, ev };
}

describe('table pointer controller', () => {
  it('a short press on a piece is a tap on it', () => {
    const { controller, el, ev, taps, view } = rig();
    controller.down(el, ev(1, 50, 50, 7));
    controller.move(el, ev(1, 52, 51));
    controller.up(el, ev(1, 52, 51), false);
    expect(taps).toEqual([7]);
    expect(view.v).toEqual({ scale: 1, x: 0, y: 0 });
  });
  it('a long drag pans and is not a tap', () => {
    const { controller, el, ev, taps, view } = rig();
    controller.down(el, ev(1, 50, 50, 7));
    controller.move(el, ev(1, 90, 70));
    controller.up(el, ev(1, 90, 70), false);
    expect(taps).toEqual([]);
    expect(view.v.x).toBe(40);
    expect(view.v.y).toBe(20);
  });
  it('a tap on the bare table reports null', () => {
    const { controller, el, ev, taps } = rig();
    controller.down(el, ev(1, 5, 5));
    controller.up(el, ev(1, 5, 5), false);
    expect(taps).toEqual([null]);
  });
  it('two fingers spreading zoom in, with no tap', () => {
    const { controller, el, ev, taps, view } = rig();
    controller.down(el, ev(1, 100, 100));
    controller.down(el, ev(2, 200, 100));
    controller.move(el, ev(2, 300, 100));
    controller.up(el, ev(2, 300, 100), false);
    controller.up(el, ev(1, 100, 100), false);
    expect(view.v.scale).toBeCloseTo(2);
    expect(taps).toEqual([]);
  });
});

describe('the paper under the table', () => {
  it('goes round the table by the same pixels at any zoom', () => {
    for (const scale of [0.04, 0.5, 8]) {
      const r = paperRect([2000, 1000], scale);
      expect(r.x * scale).toBeCloseTo(-14);
      expect(r.y * scale).toBeCloseTo(-14);
      expect((r.width - 2000) * scale).toBeCloseTo(28);
      expect((r.height - 1000) * scale).toBeCloseTo(28);
    }
  });
});
