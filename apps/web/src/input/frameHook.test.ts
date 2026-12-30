import { describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { InputHub } from './pointer';
import type { PointerSample } from './gestures';

const sample = (x: number, y: number): PointerSample => ({
  id: 1,
  device: 'mouse',
  x,
  y,
  button: 0,
  buttons: 1,
  alt: false,
  shift: false,
  time: 0,
  onCanvas: true,
});

describe('the "before the frame" hook', () => {
  it('a coalesced move reaches the core in the same frame, before its frame()', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setMode', mode: 'lines' });
    const hub = new InputHub(client);
    hub.connectFrame();
    hub.controller.down(sample(10, 10));
    client.dispatched.length = 0;
    hub.controller.move(sample(20, 20));
    hub.controller.move(sample(30, 40));
    expect(client.dispatched).toEqual([]); // nothing goes out between frames

    const order: string[] = [];
    client.runFrame(() => {
      // This is the core's frame(): the move must already be here.
      order.push(...client.dispatched.map((c) => c.type));
      order.push('frame');
    });
    expect(order).toEqual(['pointer', 'frame']);
    expect(client.dispatched).toHaveLength(1); // the two moves coalesced into the last one
    expect(client.dispatched[0]).toMatchObject({ type: 'pointer', phase: 'move', xPx: 30, yPx: 40 });
  });

  it('stops after the disconnect', () => {
    const client = new FakeClient();
    client.dispatch({ type: 'setMode', mode: 'lines' });
    const hub = new InputHub(client);
    const off = hub.connectFrame();
    off();
    hub.controller.down(sample(1, 1));
    hub.controller.move(sample(5, 5));
    client.dispatched.length = 0;
    client.runFrame();
    expect(client.dispatched).toEqual([]);
  });
});
