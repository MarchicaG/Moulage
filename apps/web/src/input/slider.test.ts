import { describe, expect, it } from 'vitest';
import type { Command } from '../generated';
import { SliderGesture } from './slider';

function setup() {
  const out: Command[] = [];
  let next = 0;
  const g = new SliderGesture(
    () => ++next,
    (c) => out.push(c),
  );
  return { g, out };
}

const edit = (valueMm: number, gesture: number): Command => ({
  type: 'edit',
  edit: { type: 'setMeasurement', key: 'waist', valueMm },
  gesture,
});

describe('SliderGesture', () => {
  it('a drag is one gesture: every value joins it and the release closes it', () => {
    const { g, out } = setup();
    expect(g.change('waist', 730)).toBe(true);
    g.change('waist', 740);
    g.change('waist', 750);
    g.release();
    expect(out).toEqual([edit(730, 1), edit(740, 1), edit(750, 1), { type: 'endGesture', gesture: 1 }]);
    expect(g.open).toBeNull();
  });

  it('the next drag takes a new gesture id', () => {
    const { g, out } = setup();
    g.change('waist', 730);
    g.release();
    g.change('waist', 731);
    g.release();
    expect(out.map((c) => (c.type === 'edit' ? c.gesture : null))).toEqual([1, null, 2, null]);
  });

  it.each(['blur', 'pointercancel', 'lostpointercapture', 'hidden page'])(
    '%s closes the gesture keeping the value, never cancels it',
    () => {
      const { g, out } = setup();
      g.change('waist', 730);
      g.interrupt();
      expect(out).toEqual([edit(730, 1), { type: 'endGesture', gesture: 1 }]);
      expect(out.some((c) => c.type === 'cancelGesture')).toBe(false);
    },
  );

  it('closing twice sends one endGesture (release after blur)', () => {
    const { g, out } = setup();
    g.change('waist', 730);
    g.interrupt();
    g.release();
    expect(out.filter((c) => c.type === 'endGesture')).toHaveLength(1);
  });

  it('a gesture that never started sends nothing when closed', () => {
    const { g, out } = setup();
    g.interrupt();
    g.release();
    expect(out).toEqual([]);
  });

  it('Esc cancels the gesture and mutes the rest of the drag until the next press', () => {
    const { g, out } = setup();
    g.change('waist', 730);
    expect(g.cancel()).toBe(true);
    expect(g.change('waist', 760)).toBe(false); // the control must not follow
    g.interrupt(); // a pointercancel in the muted drag: nothing to close
    expect(out).toEqual([edit(730, 1), { type: 'cancelGesture', gesture: 1 }]);
    g.resume();
    expect(g.change('waist', 735)).toBe(true);
    expect(out.at(-1)).toEqual(edit(735, 2));
  });

  it('Esc with no open gesture does nothing', () => {
    const { g, out } = setup();
    expect(g.cancel()).toBe(false);
    expect(out).toEqual([]);
  });
});
