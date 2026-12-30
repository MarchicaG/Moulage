import { beforeEach, describe, expect, it } from 'vitest';
import type { Command, Mode, PointerDevice } from '../generated';
import { FakeClient } from '../core/fakeClient';
import { GestureController, PEN_NEAR_MS, type PointerSample } from './gestures';

/** A controller wired to a list of commands, with a mode and a gesture counter under test control. */
function setup(mode: Mode = 'lines') {
  const out: Command[] = [];
  const env = {
    mode,
    cloth: false,
    next: 0,
  };
  const c = new GestureController({
    mode: () => env.mode,
    clothOn: () => env.cloth,
    newGesture: () => ++env.next,
    emit: (cmd) => out.push(cmd),
  });
  return { c, out, env };
}

let t = 0;
function ev(
  id: number,
  device: PointerDevice,
  x: number,
  y: number,
  extra: Partial<PointerSample> = {},
): PointerSample {
  return { id, device, button: 0, buttons: 1, x, y, alt: false, shift: false, time: (t += 10), onCanvas: true, ...extra };
}

const pointer = (phase: 'down' | 'move' | 'up' | 'cancel', role: 'tool' | 'orbit' | 'pan', device: PointerDevice, x: number, y: number, gesture: number): Command => ({
  type: 'pointer',
  phase,
  xPx: x,
  yPx: y,
  role,
  device,
  gesture,
});

beforeEach(() => {
  t = 0;
});

describe('D26: one pointer', () => {
  it('mouse left in Linee sends the tool, with one gesture from down to up', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 10, 20));
    c.move(ev(1, 'mouse', 30, 40));
    c.flush();
    c.up(ev(1, 'mouse', 50, 60, { buttons: 0 }));
    expect(out).toEqual([
      pointer('down', 'tool', 'mouse', 10, 20, 1),
      pointer('move', 'tool', 'mouse', 30, 40, 1),
      pointer('up', 'tool', 'mouse', 50, 60, 1),
    ]);
  });

  it('in Corpo dragging always orbits, whatever the device', () => {
    for (const device of ['mouse', 'pen', 'touch'] as const) {
      const { c, out } = setup('body');
      c.down(ev(1, device, 1, 2));
      expect(out).toEqual([pointer('down', 'orbit', device, 1, 2, 1)]);
    }
  });

  it('in Corpo with a garment on, a press is the core’s to give to the cloth or to the view (D160)', () => {
    for (const device of ['mouse', 'pen', 'touch'] as const) {
      const { c, out, env } = setup('body');
      env.cloth = true;
      c.down(ev(1, device, 1, 2));
      expect(out).toEqual([pointer('down', 'tool', device, 1, 2, 1)]);
    }
    // The right button and Alt still turn the view, over the cloth too.
    const { c, out, env } = setup('body');
    env.cloth = true;
    c.down(ev(1, 'mouse', 1, 2, { button: 2 }));
    c.up(ev(1, 'mouse', 1, 2, { button: 2 }));
    c.down(ev(1, 'mouse', 1, 2, { alt: true }));
    expect(out.map((o) => (o.type === 'pointer' ? o.role : ''))).toEqual(['orbit', 'orbit', 'orbit']);
  });

  it('a second finger lets go of the cloth and takes the view', () => {
    const { c, out, env } = setup('body');
    env.cloth = true;
    c.down(ev(1, 'touch', 10, 10));
    c.move(ev(1, 'touch', 30, 10));
    c.flush();
    c.down(ev(2, 'touch', 100, 10));
    c.move(ev(2, 'touch', 120, 10));
    c.flush();
    expect(out.map((o) => (o.type === 'pointer' ? o.phase : o.type))).toEqual(['down', 'move', 'cancel', 'cameraPan', 'cameraZoom']);
  });

  it('mouse right and Alt+left orbit, middle and Shift+left pan', () => {
    const roles: [Partial<PointerSample>, 'orbit' | 'pan'][] = [
      [{ button: 2 }, 'orbit'],
      [{ button: 0, alt: true }, 'orbit'],
      [{ button: 1 }, 'pan'],
      [{ button: 0, shift: true }, 'pan'],
    ];
    for (const [extra, role] of roles) {
      const { c, out } = setup('lines');
      c.down(ev(1, 'mouse', 5, 5, extra));
      expect(out).toEqual([pointer('down', role, 'mouse', 5, 5, 1)]);
    }
  });

  it('other mouse buttons do nothing', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 5, 5, { button: 3 }));
    c.move(ev(1, 'mouse', 9, 9));
    c.flush();
    c.up(ev(1, 'mouse', 9, 9));
    expect(out).toEqual([]);
  });

  it('the pen is the tool', () => {
    const { c, out } = setup('lines');
    c.down(ev(7, 'pen', 3, 4));
    expect(out).toEqual([pointer('down', 'tool', 'pen', 3, 4, 1)]);
  });

  it('a finger is the tool while no pen has been seen', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 3, 4));
    expect(out).toEqual([pointer('down', 'tool', 'touch', 3, 4, 1)]);
  });

  it('once a pen has been seen a finger orbits', () => {
    const { c, out } = setup('lines');
    c.move(ev(9, 'pen', 0, 0, { buttons: 0 }));
    expect(c.penHasBeenSeen).toBe(true);
    c.penLeft();
    c.down(ev(1, 'touch', 3, 4));
    expect(out).toEqual([pointer('down', 'orbit', 'touch', 3, 4, 1)]);
  });

  it('a new pointerdown always gets a new gesture id, also the ones that are ignored', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 0, 0));
    c.up(ev(1, 'mouse', 0, 0));
    c.down(ev(1, 'mouse', 0, 0));
    c.up(ev(1, 'mouse', 0, 0));
    c.down(ev(2, 'mouse', 0, 0, { button: 3 })); // ignored, but takes id 3
    c.down(ev(3, 'mouse', 0, 0));
    const ids = out.filter((o) => o.type === 'pointer' && o.phase === 'down').map((o) => (o.type === 'pointer' ? o.gesture : -1));
    expect(ids).toEqual([1, 2, 4]);
  });

  it('the gesture map reads the mode when the pointer goes down, not later', () => {
    const { c, out, env } = setup('lines');
    c.down(ev(1, 'mouse', 0, 0));
    env.mode = 'body';
    c.move(ev(1, 'mouse', 5, 5));
    c.flush();
    expect(out.map((o) => (o.type === 'pointer' ? o.role : null))).toEqual(['tool', 'tool']);
  });
});

describe('Pezzi: the pointer reaches the core', () => {
  it('hover is sent in Pezzi and not in Corpo', () => {
    const { c, out, env } = setup('pieces');
    c.move(ev(1, 'mouse', 7, 8, { buttons: 0 }));
    c.flush();
    expect(out).toEqual([{ type: 'hover', xPx: 7, yPx: 8, device: 'mouse' }]);
    out.length = 0;
    env.mode = 'body';
    c.move(ev(1, 'mouse', 9, 9, { buttons: 0 }));
    c.flush();
    expect(out).toEqual([]);
  });

  it('a pen hovers in Pezzi too', () => {
    const { c, out } = setup('pieces');
    c.move(ev(1, 'pen', 7, 8, { buttons: 0 }));
    c.flush();
    expect(out).toEqual([{ type: 'hover', xPx: 7, yPx: 8, device: 'pen' }]);
  });

  it('a tap and a drag are both the tool role: the core decides which one it was', () => {
    const { c, out } = setup('pieces');
    c.down(ev(1, 'mouse', 10, 20));
    c.up(ev(1, 'mouse', 10, 20, { buttons: 0 }));
    c.down(ev(2, 'mouse', 10, 20));
    c.move(ev(2, 'mouse', 90, 20));
    c.flush();
    c.up(ev(2, 'mouse', 90, 20, { buttons: 0 }));
    expect(out).toEqual([
      pointer('down', 'tool', 'mouse', 10, 20, 1),
      pointer('up', 'tool', 'mouse', 10, 20, 1),
      pointer('down', 'tool', 'mouse', 10, 20, 2),
      pointer('move', 'tool', 'mouse', 90, 20, 2),
      pointer('up', 'tool', 'mouse', 90, 20, 2),
    ]);
  });

  it('pen tap is the tool, right and middle buttons still orbit and pan', () => {
    const { c, out } = setup('pieces');
    c.down(ev(1, 'pen', 1, 2));
    c.up(ev(1, 'pen', 1, 2, { buttons: 0 }));
    c.down(ev(2, 'mouse', 3, 4, { button: 2 }));
    c.up(ev(2, 'mouse', 3, 4, { button: 2, buttons: 0 }));
    c.down(ev(3, 'mouse', 5, 6, { button: 1 }));
    expect(out.filter((o) => o.type === 'pointer' && o.phase === 'down').map((o) => (o.type === 'pointer' ? o.role : ''))).toEqual(['tool', 'orbit', 'pan']);
  });

  it('a finger is the tool until a pen has been seen, then it orbits; the palm is refused near a pen', () => {
    const { c, out } = setup('pieces');
    c.down(ev(1, 'touch', 3, 4));
    c.up(ev(1, 'touch', 3, 4, { buttons: 0 }));
    expect(out[0]).toEqual(pointer('down', 'tool', 'touch', 3, 4, 1));
    out.length = 0;
    c.move(ev(9, 'pen', 0, 0, { buttons: 0 }));
    c.down(ev(2, 'touch', 5, 5)); // palm while the pen is near
    expect(out.filter((o) => o.type === 'pointer')).toEqual([]);
    c.penLeft();
    c.down(ev(3, 'touch', 3, 4));
    expect(out.at(-1)).toEqual(pointer('down', 'orbit', 'touch', 3, 4, 3));
  });

  it('two fingers cancel the tool and pan and zoom as in Linee', () => {
    const { c, out } = setup('pieces');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    expect(out).toEqual([pointer('down', 'tool', 'touch', 100, 100, 1), pointer('cancel', 'tool', 'touch', 100, 100, 1)]);
    out.length = 0;
    c.move(ev(2, 'touch', 300, 100));
    c.flush();
    expect(out).toEqual([
      { type: 'cameraPan', dxPx: 50, dyPx: 0 },
      { type: 'cameraZoom', factor: 2, xPx: 200, yPx: 100 },
    ]);
  });
});

describe('palm and pen proximity', () => {
  it('new touches are ignored while the pen is near, and counted again when it leaves', () => {
    const { c, out } = setup('lines');
    c.move(ev(9, 'pen', 0, 0, { buttons: 0 }));
    c.down(ev(1, 'touch', 5, 5));
    c.move(ev(1, 'touch', 6, 6));
    c.flush();
    c.up(ev(1, 'touch', 6, 6));
    expect(out).toEqual([]);
    c.penLeft();
    c.down(ev(2, 'touch', 5, 5));
    expect(out).toEqual([pointer('down', 'orbit', 'touch', 5, 5, 2)]);
  });

  it('a pen that disappeared without a leave event stops counting after a while', () => {
    const { c, out } = setup('lines');
    c.move(ev(9, 'pen', 0, 0, { buttons: 0, time: 1000 }));
    c.down(ev(1, 'touch', 5, 5, { time: 1000 + PEN_NEAR_MS - 1 }));
    expect(out).toEqual([]);
    c.down(ev(2, 'touch', 5, 5, { time: 1000 + PEN_NEAR_MS }));
    expect(out).toHaveLength(1);
  });

  it('a pen touching the screen cancels the finger gesture that was open', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 5, 5));
    c.down(ev(9, 'pen', 50, 50));
    expect(out).toEqual([
      pointer('down', 'tool', 'touch', 5, 5, 1),
      pointer('cancel', 'tool', 'touch', 5, 5, 1),
      pointer('down', 'tool', 'pen', 50, 50, 2),
    ]);
  });

  it('a mouse that goes down while a finger is down is ignored', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 5, 5));
    c.down(ev(2, 'mouse', 5, 5));
    expect(out).toEqual([pointer('down', 'tool', 'touch', 5, 5, 1)]);
  });
});

describe('two fingers', () => {
  it('cancel the first finger, then pan with the centroid and zoom with the pinch', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    expect(out).toEqual([pointer('down', 'tool', 'touch', 100, 100, 1), pointer('cancel', 'tool', 'touch', 100, 100, 1)]);
    out.length = 0;

    // Both fingers move right by 10: centroid pans, distance is unchanged.
    c.move(ev(1, 'touch', 110, 100));
    c.move(ev(2, 'touch', 210, 100));
    c.flush();
    expect(out).toEqual([{ type: 'cameraPan', dxPx: 10, dyPx: 0 }]);
    out.length = 0;

    // The second finger moves away by 100 px: distance 100 -> 200, centroid moves 50.
    c.move(ev(2, 'touch', 310, 100));
    c.flush();
    expect(out).toHaveLength(2);
    expect(out[0]).toEqual({ type: 'cameraPan', dxPx: 50, dyPx: 0 });
    expect(out[1]).toEqual({ type: 'cameraZoom', factor: 2, xPx: 210, yPx: 100 });
  });

  it('collect the moves of both fingers into one pan and one zoom per frame', () => {
    const { c, out } = setup('body');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    out.length = 0;
    c.move(ev(1, 'touch', 100, 90));
    c.move(ev(2, 'touch', 200, 90));
    c.move(ev(1, 'touch', 100, 80));
    c.move(ev(2, 'touch', 200, 80));
    c.flush();
    expect(out).toEqual([{ type: 'cameraPan', dxPx: 0, dyPx: -20 }]);
    c.flush();
    expect(out).toHaveLength(1);
  });

  it('a finger that lifts leaves the other one inert, and the third finger is ignored', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    c.down(ev(3, 'touch', 300, 100));
    out.length = 0;
    c.up(ev(3, 'touch', 300, 100)); // the ignored one lifts: the pair goes on
    c.move(ev(1, 'touch', 120, 100));
    c.move(ev(2, 'touch', 220, 100));
    c.flush();
    expect(out).toEqual([{ type: 'cameraPan', dxPx: 20, dyPx: 0 }]);
    out.length = 0;
    c.up(ev(2, 'touch', 220, 100));
    c.move(ev(1, 'touch', 300, 300));
    c.flush();
    c.up(ev(1, 'touch', 300, 300));
    expect(out).toEqual([]);
    expect(c.active).toBe(false);
  });

  it('after both lifted a single finger works again', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    c.up(ev(1, 'touch', 100, 100));
    c.up(ev(2, 'touch', 200, 100));
    out.length = 0;
    c.down(ev(3, 'touch', 1, 1));
    expect(out).toEqual([pointer('down', 'tool', 'touch', 1, 1, 3)]);
  });

  it('use a gesture id for each finger, although only the first reaches the core', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 100, 100));
    c.down(ev(2, 'touch', 200, 100));
    c.up(ev(1, 'touch', 100, 100));
    c.up(ev(2, 'touch', 200, 100));
    c.down(ev(3, 'touch', 1, 1));
    expect(out.at(-1)).toMatchObject({ type: 'pointer', phase: 'down', gesture: 3 });
  });
});

describe('wheel, trackpad pinch and the strip', () => {
  it('the wheel zooms on the cursor: scroll up zooms in, scroll down zooms out', () => {
    const { c, out } = setup('lines');
    c.wheel({ x: 30, y: 40, deltaY: -100, deltaMode: 0, ctrl: false });
    c.flush();
    c.wheel({ x: 30, y: 40, deltaY: 100, deltaMode: 0, ctrl: false });
    c.flush();
    expect(out).toHaveLength(2);
    const [a, b] = out;
    expect(a).toMatchObject({ type: 'cameraZoom', xPx: 30, yPx: 40 });
    expect(a?.type === 'cameraZoom' && a.factor).toBeGreaterThan(1);
    expect(b?.type === 'cameraZoom' && b.factor).toBeLessThan(1);
  });

  it('a trackpad pinch (ctrl wheel) zooms more per unit than the wheel', () => {
    const wheel = setup();
    wheel.c.wheel({ x: 0, y: 0, deltaY: -5, deltaMode: 0, ctrl: false });
    wheel.c.flush();
    const pinch = setup();
    pinch.c.wheel({ x: 0, y: 0, deltaY: -5, deltaMode: 0, ctrl: true });
    pinch.c.flush();
    const f = (cmds: Command[]) => (cmds[0]?.type === 'cameraZoom' ? cmds[0].factor : NaN);
    expect(f(pinch.out)).toBeGreaterThan(f(wheel.out));
  });

  it('wheel events of one frame are one zoom command, factors multiplied', () => {
    const { c, out } = setup();
    for (let i = 0; i < 5; i++) c.wheel({ x: 1, y: 2, deltaY: -10, deltaMode: 0, ctrl: false });
    c.flush();
    expect(out).toHaveLength(1);
    const single = setup();
    single.c.wheel({ x: 1, y: 2, deltaY: -50, deltaMode: 0, ctrl: false });
    single.c.flush();
    const f = (cmds: Command[]) => (cmds[0]?.type === 'cameraZoom' ? cmds[0].factor : NaN);
    expect(f(out)).toBeCloseTo(f(single.out), 10);
  });

  it('the factor of a frame is bounded and always finite and positive', () => {
    const { c, out } = setup();
    c.wheel({ x: 0, y: 0, deltaY: -1e9, deltaMode: 2, ctrl: true });
    c.wheel({ x: 0, y: 0, deltaY: Number.NaN, deltaMode: 0, ctrl: false });
    c.flush();
    const z = out[0];
    expect(z?.type === 'cameraZoom' && Number.isFinite(z.factor) && z.factor > 0 && z.factor <= 4).toBe(true);
  });

  it('the strip orbits sideways, one command per frame', () => {
    const { c, out } = setup();
    c.orbitStrip(3);
    c.orbitStrip(4);
    c.orbitStrip(Number.NaN);
    c.flush();
    c.flush();
    expect(out).toEqual([{ type: 'cameraOrbit', dxPx: 7, dyPx: 0 }]);
  });
});

describe('cancel', () => {
  it('pointercancel and lostpointercapture cancel the gesture at its last position', () => {
    // Both DOM events end up in `cancel(id)`.
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 10, 10));
    c.move(ev(1, 'mouse', 20, 30));
    c.cancel(1);
    expect(out).toEqual([pointer('down', 'tool', 'mouse', 10, 10, 1), pointer('cancel', 'tool', 'mouse', 20, 30, 1)]);
    // The move that was waiting is dropped, not sent after the cancel.
    c.flush();
    expect(out).toHaveLength(2);
  });

  it('lostpointercapture after a normal up does nothing', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 10, 10));
    c.up(ev(1, 'mouse', 10, 10));
    c.cancel(1);
    expect(out.map((o) => (o.type === 'pointer' ? o.phase : o.type))).toEqual(['down', 'up']);
  });

  it('blur and a hidden page (reset) cancel the open gesture and forget the touches', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 10, 10));
    c.reset();
    expect(out).toEqual([pointer('down', 'tool', 'mouse', 10, 10, 1), pointer('cancel', 'tool', 'mouse', 10, 10, 1)]);
    expect(c.active).toBe(false);

    const two = setup('lines');
    two.c.down(ev(1, 'touch', 0, 0));
    two.c.down(ev(2, 'touch', 9, 0));
    two.c.reset();
    expect(two.c.active).toBe(false);
    two.out.length = 0;
    two.c.down(ev(3, 'touch', 1, 1));
    expect(two.out).toEqual([pointer('down', 'tool', 'touch', 1, 1, 3)]);
  });

  it('reset with nothing open sends nothing', () => {
    const { c, out } = setup();
    c.reset();
    expect(out).toEqual([]);
  });

  it('Esc cancels the gesture and mutes the rest of the drag', () => {
    const { c, out } = setup('lines');
    expect(c.escape()).toBe(false);
    c.down(ev(1, 'mouse', 10, 10));
    expect(c.escape()).toBe(true);
    c.move(ev(1, 'mouse', 99, 99));
    c.flush();
    c.up(ev(1, 'mouse', 99, 99));
    expect(out).toEqual([pointer('down', 'tool', 'mouse', 10, 10, 1), pointer('cancel', 'tool', 'mouse', 10, 10, 1)]);
    // A new press works.
    c.down(ev(1, 'mouse', 1, 1));
    expect(out.at(-1)).toEqual(pointer('down', 'tool', 'mouse', 1, 1, 2));
  });

  it('Esc on a finger that is down leaves the touch known: a second finger still pans', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'touch', 100, 100));
    c.escape();
    out.length = 0;
    c.down(ev(2, 'touch', 200, 100));
    c.move(ev(2, 'touch', 210, 100));
    c.flush();
    // The pair starts from the position the first finger had when Esc came: centroid 150 -> 155.
    expect(out).toEqual([
      { type: 'cameraPan', dxPx: 5, dyPx: 0 },
      { type: 'cameraZoom', factor: 1.1, xPx: 155, yPx: 100 },
    ]);
  });
});

describe('coalescence', () => {
  it('many moves in a frame are one move, the last', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 0, 0));
    out.length = 0;
    for (let i = 1; i <= 10; i++) c.move(ev(1, 'mouse', i, i * 2));
    expect(c.hasPending()).toBe(true);
    c.flush();
    expect(out).toEqual([pointer('move', 'tool', 'mouse', 10, 20, 1)]);
    expect(c.hasPending()).toBe(false);
    c.flush();
    expect(out).toHaveLength(1);
  });

  it('up sends the move that was waiting first, so the core sees the last position', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 0, 0));
    c.move(ev(1, 'mouse', 5, 5));
    c.up(ev(1, 'mouse', 6, 6));
    expect(out.map((o) => (o.type === 'pointer' ? o.phase : o.type))).toEqual(['down', 'move', 'up']);
  });

  it('hovers in a frame are one hover, the last, and only in Linee', () => {
    const lines = setup('lines');
    for (let i = 1; i <= 5; i++) lines.c.move(ev(1, 'mouse', i, i, { buttons: 0 }));
    lines.c.flush();
    expect(lines.out).toEqual([{ type: 'hover', xPx: 5, yPx: 5, device: 'mouse' }]);

    const body = setup('body');
    body.c.move(ev(1, 'mouse', 5, 5, { buttons: 0 }));
    expect(body.c.hasPending()).toBe(false);
    // With a garment on there is the cloth to hover.
    body.env.cloth = true;
    body.c.move(ev(1, 'mouse', 5, 5, { buttons: 0 }));
    body.c.flush();
    expect(body.out).toEqual([{ type: 'hover', xPx: 5, yPx: 5, device: 'mouse' }]);
  });

  it('there is no hover while a button is pressed, off the canvas, or during a gesture', () => {
    const { c, out } = setup('lines');
    c.move(ev(1, 'mouse', 5, 5, { buttons: 1 }));
    c.move(ev(1, 'mouse', 5, 5, { buttons: 0, onCanvas: false }));
    c.down(ev(1, 'mouse', 5, 5));
    out.length = 0;
    c.move(ev(2, 'pen', 6, 6, { buttons: 0 }));
    c.flush();
    expect(out).toEqual([]);
  });

  it('a pen in range hovers with the pen device', () => {
    const { c, out } = setup('lines');
    c.move(ev(9, 'pen', 7, 8, { buttons: 0 }));
    c.flush();
    expect(out).toEqual([{ type: 'hover', xPx: 7, yPx: 8, device: 'pen' }]);
  });

  it('leaving the canvas ends the hover once, and only if one was sent', () => {
    const { c, out } = setup('lines');
    c.leave('mouse');
    expect(out).toEqual([]);
    c.move(ev(1, 'mouse', 5, 5, { buttons: 0 }));
    c.flush();
    c.leave('mouse');
    c.leave('mouse');
    expect(out.map((o) => o.type)).toEqual(['hover', 'hoverEnd']);
  });

  it('a hover that was waiting is dropped when the pointer leaves', () => {
    const { c, out } = setup('lines');
    c.move(ev(1, 'mouse', 5, 5, { buttons: 0 }));
    c.leave('mouse');
    c.flush();
    expect(out).toEqual([]);
  });

  it('camera commands go before the pointer move in a flush', () => {
    const { c, out } = setup('lines');
    c.down(ev(1, 'mouse', 0, 0));
    out.length = 0;
    c.move(ev(1, 'mouse', 5, 5));
    c.wheel({ x: 1, y: 1, deltaY: -50, deltaMode: 0, ctrl: false });
    c.orbitStrip(2);
    c.flush();
    expect(out.map((o) => o.type)).toEqual(['cameraOrbit', 'cameraZoom', 'pointer']);
  });
});

describe('with the fake client', () => {
  it('a tool drag raises and clears gestureActive, and Esc cancels it', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setMode', mode: 'lines' });
    const c = new GestureController({
      mode: () => client.getState()?.interaction.mode ?? 'body',
      clothOn: () => false,
      newGesture: () => client.beginGesture(),
      emit: (cmd) => client.dispatch(cmd),
    });
    c.down(ev(1, 'mouse', 1, 1));
    expect(client.getState()?.interaction.gestureActive).toBe(true);
    expect(c.escape()).toBe(true);
    expect(client.getState()?.interaction.gestureActive).toBe(false);
    expect(client.dispatched.at(-1)).toMatchObject({ type: 'pointer', phase: 'cancel', gesture: 1 });
  });
});
