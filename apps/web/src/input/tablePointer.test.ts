import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { TablePointerController, type TableView } from './tablePanZoom';
import { dragText, EdgeGesture, hitOf, NO_HIT, pressedAt, shorterHem, toMm, type DragInfo } from './tablePointer';

interface FakeEl {
  attrs: Record<string, string>;
  parent?: FakeEl;
  closest(selector: string): FakeEl | null;
  getAttribute(name: string): string | null;
}

/** A fake DOM element that knows its `data-` attributes and its ancestors, enough for `hitOf`. */
function el(attrs: Record<string, string>, parent?: FakeEl): EventTarget {
  const self: FakeEl = {
    attrs,
    parent,
    closest(selector: string) {
      const name = /\[([a-z-]+)\]/.exec(selector)?.[1] ?? '';
      for (let n: FakeEl | undefined = self; n !== undefined; n = n.parent) if (name in n.attrs) return n;
      return null;
    },
    getAttribute: (name: string) => attrs[name] ?? null,
  };
  return self as unknown as EventTarget;
}

const piece = el({ 'data-piece-id': '1' });

describe('hitOf', () => {
  it('a band of the margin is a margin of its piece and line, to be grabbed', () => {
    expect(hitOf(el({ 'data-hit': 'margin', 'data-curve': '2' }, piece as unknown as FakeEl))).toEqual({ target: { type: 'margin', piece: 1, curve: 2 }, grab: true });
  });
  it('the line of an edge selects it, and is grabbed only on the hem', () => {
    expect(hitOf(el({ 'data-hit': 'edge', 'data-curve': '3', 'data-grab': 'false' }, piece as unknown as FakeEl))).toEqual({
      target: { type: 'edge', piece: 1, curve: 3 },
      grab: false,
    });
    expect(hitOf(el({ 'data-hit': 'edge', 'data-curve': '1', 'data-grab': 'true' }, piece as unknown as FakeEl)).grab).toBe(true);
  });
  it('a part that carries its own piece (the hem handle) needs no group above', () => {
    expect(hitOf(el({ 'data-hit': 'edge', 'data-piece-id': '4', 'data-curve': '1', 'data-grab': 'true' })).target).toEqual({ type: 'edge', piece: 4, curve: 1 });
  });
  it('the inside of a piece is the piece, the rest is the bare table', () => {
    expect(hitOf(piece)).toEqual({ target: { type: 'piece', piece: 1 }, grab: false });
    expect(hitOf(el({}))).toEqual(NO_HIT);
    expect(hitOf(null)).toEqual(NO_HIT);
  });
});

describe('toMm', () => {
  it('undoes the pan and the zoom of the table', () => {
    expect(toMm({ scale: 2, x: 100, y: 40 }, { x: 300, y: 140 })).toEqual([100, 50]);
  });
});

describe('dragText', () => {
  const table = sampleTable().pattern.pieces;
  it('is the margin in mm while a margin is dragged', () => {
    expect(dragText(table, { kind: 'margin', piece: 0, curve: 2 })).toBe('15 mm');
    expect(dragText(table, { kind: 'margin', piece: 0, curve: 1 })).toBe('30 mm');
  });
  it('is "orlo +N mm" for the hem, and empty for an edge that is gone', () => {
    expect(dragText(table, { kind: 'hem', piece: 0, curve: 1 })).toBe('orlo +0 mm');
    const dropped = table.map((p) => ({ ...p, edges: p.edges.map((e) => (e.curve === 1 ? { ...e, dropMm: 40 } : e)) }));
    expect(dragText(dropped, { kind: 'hem', piece: 0, curve: 1 })).toBe('orlo +40 mm');
    expect(dragText(table, { kind: 'margin', piece: 9, curve: 2 })).toBe('');
  });
  it('says the hem is getting shorter while a hem that does not fit is dragged up (M2 review 2, n3)', () => {
    const at = (mm: number, refused: boolean) =>
      table.map((p) => ({
        ...p,
        edges: p.edges.map((e) => (e.curve === 1 ? { ...e, dropMm: mm } : e)),
        refused: refused ? { type: 'hemCrossing' as const, curve: 1, piece: 0 } : null,
      }));
    const drag = { kind: 'hem' as const, piece: 0, curve: 1, x: 0, y: 0, fromMm: 700 };
    expect(dragText(at(650, true), drag)).toBe('orlo +650 mm · non entra ancora');
    expect(shorterHem(at(650, true), drag)).toEqual({ curve: 1, mm: 650 });
    // In: nothing more to say. Going down the core stops the drag where it fits.
    expect(dragText(at(350, false), drag)).toBe('orlo +350 mm');
    expect(shorterHem(at(700, true), drag)).toBeNull();
    expect(shorterHem(at(650, true), { ...drag, kind: 'margin' })).toBeNull();
    expect(shorterHem(at(650, true), { ...drag, curve: 2 })).toBeNull();
  });
});

function rig() {
  const client = new FakeClient();
  client.showSampleTable();
  const view: { v: TableView } = { v: { scale: 1, x: 10, y: 20 } };
  const drags: (DragInfo | null)[] = [];
  const edge = new EdgeGesture(client, () => view.v, (d) => drags.push(d));
  const taps: string[] = [];
  const controller = new TablePointerController({
    edge,
    getView: () => view.v,
    setView: (v) => (view.v = v),
    hitAt: (t) => (t as { hit?: ReturnType<typeof hitOf> } | null)?.hit ?? NO_HIT,
    tap: (hit, p) => {
      taps.push(hit.target.type);
      if (hit.target.type === 'edge') edge.tap(hit, p);
    },
  });
  const host = { getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {}, releasePointerCapture() {} } as unknown as Element;
  const ev = (id: number, x: number, y: number, hit?: ReturnType<typeof hitOf>) =>
    ({ pointerId: id, clientX: x, clientY: y, target: { hit } }) as unknown as PointerEvent;
  const sent = () => client.dispatched.filter((c) => c.type === 'patternPointer');
  return { client, view, drags, edge, taps, controller, host, ev, sent };
}

const margin = { target: { type: 'margin', piece: 0, curve: 2 }, grab: true } as const;
const hem = { target: { type: 'edge', piece: 0, curve: 1 }, grab: true } as const;

describe('edge gestures on the table', () => {
  it('a drag from a margin sends down, the moves of one frame as one, and up, in table mm', () => {
    const { client, controller, host, ev, sent, view, drags } = rig();
    controller.down(host, ev(1, 280, 320, margin));
    expect(sent()[0]).toMatchObject({ phase: 'down', atMm: [270, 300], target: margin.target });
    expect(client.getState()?.interaction.gestureActive).toBe(true);
    controller.move(host, ev(1, 285, 320));
    controller.move(host, ev(1, 290, 320));
    expect(sent()).toHaveLength(1); // coalesced until the frame
    client.runFrame();
    expect(sent()).toHaveLength(2);
    expect(sent()[1]).toMatchObject({ phase: 'move', atMm: [280, 300] });
    controller.up(host, ev(1, 290, 320), false);
    expect(sent()[2]).toMatchObject({ phase: 'up', atMm: [280, 300] });
    expect(new Set(sent().map((c) => (c as { gesture: number }).gesture)).size).toBe(1);
    expect(view.v).toEqual({ scale: 1, x: 10, y: 20 }); // no pan
    expect(drags[0]).toMatchObject({ kind: 'margin', piece: 0, curve: 2, x: 280, y: 320 });
    expect(drags[drags.length - 1]).toBeNull();
  });
  it('the fake core follows the finger: the margin of the side in mm, undone by a cancel', () => {
    const { client, controller, host, ev } = rig();
    // The side seam of the front is at x ≈ 256 on piece 0 (at 30, 30): a point 15 mm outside it.
    controller.down(host, ev(1, 30 + 256 + 10 + 10, 30 + 360 + 20, margin));
    controller.move(host, ev(1, 30 + 256 + 10 + 18, 30 + 360 + 20));
    client.runFrame();
    expect(client.getState()?.pattern.pieces[0]?.edges.find((e) => e.curve === 2)?.allowanceMm).toBeGreaterThan(15);
    controller.up(host, ev(1, 30 + 256 + 10 + 18, 30 + 360 + 20), false);
    const grew = client.getState()?.pattern.pieces[0]?.edges.find((e) => e.curve === 2)?.allowanceMm;
    expect(grew).toBeGreaterThan(15);
  });
  it('the slider of a zip: a finger that trembles is a tap, a real move drags it', () => {
    const { client, controller, host, ev, sent, drags } = rig();
    const zip = { target: { type: 'closure', piece: 0, curve: 2 }, grab: true } as const;
    controller.down(host, ev(1, 100, 100, zip));
    controller.move(host, ev(1, 103, 102));
    client.runFrame();
    controller.up(host, ev(1, 103, 102), false);
    expect(sent()).toMatchObject([
      { phase: 'down', atMm: [90, 80], target: zip.target },
      { phase: 'up', atMm: [90, 80] },
    ]);
    expect(drags[0]).toMatchObject({ kind: 'zip' });
    controller.down(host, ev(1, 100, 100, zip));
    controller.move(host, ev(1, 100, 140));
    client.runFrame();
    controller.up(host, ev(1, 100, 140), false);
    expect(sent().slice(2)).toMatchObject([{ phase: 'down' }, { phase: 'move', atMm: [90, 120] }, { phase: 'up', atMm: [90, 120] }]);
  });
  it('the handle of a slit: a target of its own, a tap that trembles is still a tap', () => {
    const { client, controller, host, ev, sent, drags } = rig();
    const slit = hitOf(el({ 'data-hit': 'slit', 'data-piece-id': '0', 'data-curve': '2' }));
    expect(slit).toEqual({ target: { type: 'slit', piece: 0, curve: 2 }, grab: true });
    controller.down(host, ev(1, 100, 100, slit));
    controller.move(host, ev(1, 103, 102));
    client.runFrame();
    controller.up(host, ev(1, 103, 102), false);
    expect(sent()).toMatchObject([{ phase: 'down', atMm: [90, 80], target: slit.target }, { phase: 'up', atMm: [90, 80] }]);
    expect(drags[0]).toMatchObject({ kind: 'slit' });
  });
  it('where a zip and a slit overlap the nearer handle is pressed; anything else is left as it is', () => {
    const handle = (kind: string, y: number) => {
      const self = { kind, closest: () => self, getBoundingClientRect: () => ({ left: 0, top: y - 24, width: 48, height: 48 }) };
      return self as unknown as Element;
    };
    const [zip, slit] = [handle('zip', 100), handle('slit', 120)];
    const under = () => [slit, zip];
    expect(pressedAt(slit, { x: 24, y: 104 }, under)).toBe(zip);
    expect(pressedAt(slit, { x: 24, y: 118 }, under)).toBe(slit);
    const band = { closest: () => null } as unknown as Element;
    expect(pressedAt(band, { x: 24, y: 104 }, under)).toBe(band);
    expect(pressedAt(null, { x: 24, y: 104 }, under)).toBeNull();
  });
  it('dragging the hem down lengthens it in steps of 5 mm', () => {
    const { client, controller, host, ev, drags } = rig();
    controller.down(host, ev(1, 100, 100, hem));
    controller.move(host, ev(1, 100, 142));
    client.runFrame();
    controller.up(host, ev(1, 100, 142), false);
    const drops = client.getState()?.pattern.pieces.map((p) => p.edges.find((e) => e.curve === 1)?.dropMm);
    expect(drops).toEqual([40, 40]);
    // The drop at the grab rides with the drag, for the number beside the finger.
    expect(drags[0]).toMatchObject({ kind: 'hem', curve: 1, fromMm: 0 });
  });
  it('a second finger turns the gesture into a pan and cancels it', () => {
    const { client, controller, host, ev, sent, view } = rig();
    controller.down(host, ev(1, 100, 100, hem));
    controller.move(host, ev(1, 100, 142));
    client.runFrame();
    controller.down(host, ev(2, 200, 100));
    expect(sent().map((c) => (c as { phase: string }).phase)).toEqual(['down', 'move', 'cancel']);
    expect(client.getState()?.interaction.gestureActive).toBe(false);
    expect(client.getState()?.pattern.pieces[0]?.edges.find((e) => e.curve === 1)?.dropMm).toBe(0); // reverted
    controller.move(host, ev(2, 240, 100));
    expect(view.v).not.toEqual({ scale: 1, x: 10, y: 20 }); // the two fingers move the table
    controller.up(host, ev(2, 240, 100), false);
    controller.up(host, ev(1, 100, 142), false);
    expect(sent()).toHaveLength(3); // no `up` after the cancel
  });
  it('a cancelled pointer cancels the gesture', () => {
    const { controller, host, ev, sent } = rig();
    controller.down(host, ev(1, 100, 100, margin));
    controller.up(host, ev(1, 100, 100), true);
    expect(sent().map((c) => (c as { phase: string }).phase)).toEqual(['down', 'cancel']);
  });
  it('waits for the end of another gesture: the press pans', () => {
    const { client, controller, host, ev, sent, view } = rig();
    client.setInteraction({ gestureActive: true });
    controller.down(host, ev(1, 100, 100, margin));
    controller.move(host, ev(1, 140, 100));
    controller.up(host, ev(1, 140, 100), false);
    expect(sent()).toHaveLength(0);
    expect(view.v.x).toBe(50);
  });
  it('a tap on an edge that is not the hem selects it with a down and an up', () => {
    const { client, controller, host, ev, sent } = rig();
    controller.down(host, ev(1, 100, 100, { target: { type: 'edge', piece: 1, curve: 2 }, grab: false }));
    controller.up(host, ev(1, 100, 100), false);
    expect(sent().map((c) => (c as { phase: string }).phase)).toEqual(['down', 'up']);
    expect(client.getState()?.interaction.selection).toEqual({ type: 'edge', piece: 1, curve: 2 });
  });
  it('a drag on the bare table or on a piece pans and sends nothing', () => {
    const { controller, host, ev, sent, view } = rig();
    controller.down(host, ev(1, 100, 100, { target: { type: 'piece', piece: 0 }, grab: false }));
    controller.move(host, ev(1, 130, 100));
    controller.up(host, ev(1, 130, 100), false);
    expect(sent()).toHaveLength(0);
    expect(view.v.x).toBe(40);
  });
});
