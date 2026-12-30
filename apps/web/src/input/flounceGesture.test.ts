import { describe, expect, it } from 'vitest';
import type { Command } from '../generated';
import { handleSpec, FlounceGesture, FlounceTableDrag, WAVES_TRAVEL_PX, type FlounceDragInfo } from './flounceGesture';

/** The core as a gesture sees it: what was sent, and the frames when the test says so. */
function host(gestureActive = false) {
  const sent: Command[] = [];
  const frames = new Set<() => void>();
  let id = 0;
  const client = {
    dispatch: (c: Command) => void sent.push(c),
    beginGesture: () => ++id,
    beforeFrame: (f: () => void) => {
      frames.add(f);
      return () => void frames.delete(f);
    },
    getState: () => ({ interaction: { gestureActive }, pattern: { flounces: [{ curve: 1, depthMm: 80, askedFullness: 2, fullness: 2, problem: null }] } }),
  } as unknown as ConstructorParameters<typeof FlounceGesture>[0];
  return { client, sent, frames, frame: () => frames.forEach((f) => f()) };
}
const flounce = { curve: 1, depthMm: 80, askedFullness: 2 };
const values = (sent: Command[]) => sent.flatMap((c) => (c.type === 'setFlounce' && c.flounce !== null ? [[c.flounce.depthMm, c.flounce.fullness]] : []));

describe('a drag of the flounce', () => {
  it('sends one command per frame at most, none for the same value, all of one gesture', () => {
    const { client, sent, frame } = host();
    const g = new FlounceGesture(client);
    g.begin(flounce);
    for (let mm = 80; mm <= 100; mm++) g.to('depth', mm);
    expect(sent).toEqual([]);
    frame();
    frame();
    g.to('depth', 101);
    frame();
    expect(values(sent)).toEqual([[100, 2]]);
    g.to('depth', 111);
    g.end();
    expect(values(sent)).toEqual([[100, 2], [110, 2]]);
    expect(sent.at(-1)).toEqual({ type: 'endGesture', gesture: 1 });
    expect(new Set(sent.map((c) => ('gesture' in c ? c.gesture : null)))).toEqual(new Set([1]));
  });

  it('keeps to the limits and the steps', () => {
    expect(handleSpec({ depthMm: 12, fullness: 9 })).toEqual({ depthMm: 50, fullness: 3 });
    expect(handleSpec({ depthMm: 412, fullness: 0 })).toEqual({ depthMm: 150, fullness: 1.5 });
    expect(handleSpec({ depthMm: 83, fullness: 2.2499 })).toEqual({ depthMm: 85, fullness: 2.2 });
  });

  it('a press that changes nothing sends nothing; Esc gives it up', () => {
    const { client, sent, frame, frames } = host();
    const g = new FlounceGesture(client);
    g.begin(flounce);
    g.end();
    expect(sent).toEqual([]);
    g.begin(flounce);
    g.to('waves', 2.6);
    frame();
    g.cancel();
    g.to('waves', 3);
    frame();
    expect(sent.map((c) => c.type)).toEqual(['setFlounce', 'cancelGesture']);
    g.dispose();
    expect(frames.size).toBe(0);
  });
});

describe('the handles on the table', () => {
  const axes = { out: [0, 1], side: [1, 0] } as const;
  const make = (locked = false) => {
    const h = host(locked);
    const seen: (FlounceDragInfo | null)[] = [];
    let taps = 0;
    const drag = new FlounceTableDrag(h.client, () => ({ scale: 0.5 }), () => axes, (d) => seen.push(d), () => taps++);
    return { ...h, drag, seen, taps: () => taps };
  };
  const hit = (flounce: 'depth' | 'waves') => ({ target: { type: 'none' }, grab: true, flounce }) as const;

  it('the depth follows the finger at the scale of the table, the waves over a fixed way', () => {
    const { drag, sent, frame, seen } = make();
    expect(drag.start(hit('depth'), { x: 10, y: 10 })).toBe(true);
    drag.move({ x: 90, y: 20 });
    frame();
    drag.end({ x: 90, y: 20 });
    expect(values(sent)).toEqual([[100, 2]]);
    expect(seen.at(-1)).toBeNull();
    drag.start(hit('waves'), { x: 10, y: 10 });
    drag.end({ x: 10 + WAVES_TRAVEL_PX / 3, y: 200 });
    expect(values(sent).at(-1)).toEqual([80, 2.5]);
  });

  it('a finger that trembles is a tap; nothing starts while another gesture is open', () => {
    const { drag, sent, taps } = make();
    drag.start(hit('depth'), { x: 10, y: 10 });
    drag.end({ x: 12, y: 13 });
    expect([sent.length, taps(), drag.active]).toEqual([0, 1, false]);
    expect(make(true).drag.start(hit('depth'), { x: 0, y: 0 })).toBe(false);
  });
});
