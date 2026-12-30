import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Command, InteractionView } from '../generated';
import { FakeClient } from '../core/fakeClient';
import { strings } from '../strings';
import { CoreProvider } from '../core/react';
import { EaseControl, EaseGesture, easeGainText } from './EaseControl';
import { rememberReference, traceOffer } from './linesLogic';

const inter = (over: Partial<InteractionView>): InteractionView => ({
  mode: 'lines',
  selection: null,
  hover: 'none',
  hoverMoves: false,
  snap: null,
  gestureActive: false,
  referenceUnderPointer: null,
  pullingCloth: false,
  ...over,
});

describe('the gains of the ease', () => {
  it('read as the core gives them, rounded to the mm', () => {
    expect(easeGainText([63.7, 62.1, 63.7], [true, true, true])).toBe('+64 mm al seno · +62 in vita · +64 ai fianchi');
  });
  it('only of the girths the garment reaches: trousers have no bust', () => {
    expect(easeGainText([5, 5, 62.8], [false, true, true])).toBe('+5 mm in vita · +63 ai fianchi');
    expect(easeGainText([5, 5, 62.8], [false, false, false])).toBe('');
  });
  it('the chips are in the range of the core and say what the garment is', () => {
    const mms = strings.ease.presets.map((p) => p.mm);
    expect(mms).toEqual([0, 5, 10, 20]);
    expect(strings.ease.help).not.toMatch(/tira/i);
  });
});

describe('the ease held at the waist or at the bust', () => {
  it('is said while the core says so, and only then', () => {
    const client = new FakeClient();
    const html = () => renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(EaseControl) }));
    client.setAvatar({ easeMm: 10, easeGainMm: [5, 5, 63] });
    expect(html()).not.toContain('ease-waist');
    client.setAvatar({ waistHeld: true });
    expect(html()).toContain(strings.ease.waistHeld);
    expect(html()).not.toContain('ease-bust');
    client.setAvatar({ waistHeld: false, bustHeld: true });
    expect(html()).toContain(strings.ease.bustHeld);
    expect(html()).not.toContain('ease-waist');
  });
});

describe('the drag of the ease slider', () => {
  it('is one gesture: every step joins it and the release closes it', () => {
    const c = new FakeClient();
    const sent: Command[] = [];
    const g = new EaseGesture(() => c.beginGesture(), (cmd) => {
      sent.push(cmd);
      c.dispatch(cmd);
    });
    g.change(3);
    g.change(7);
    g.close();
    g.close();
    expect(sent.map((s) => s.type)).toEqual(['edit', 'edit', 'endGesture']);
    const ids = new Set(sent.map((s) => (s as { gesture: number }).gesture));
    expect(ids.size).toBe(1);
    expect(c.getState()?.avatar.easeMm).toBe(7);
  });
});

describe('the chip "Ricalca"', () => {
  it('is offered for the reference under the pointer, with its name', () => {
    expect(traceOffer(inter({ referenceUnderPointer: 'armholeL' }), null)).toBe('armholeL');
    expect(strings.trace.armholeL).toBe('Ricalca il giromanica');
    expect(strings.trace.waist).toBe('Ricalca la vita');
  });
  it('is not offered outside Linee, nor for the middle lines', () => {
    expect(traceOffer(inter({ mode: 'body', referenceUnderPointer: 'waist' }), 'waist')).toBeNull();
    expect(traceOffer(inter({}), 'centerFront')).toBeNull();
  });
  it('a finger leaves no hover: the snap of the touch is kept after the lift, a new press elsewhere forgets it', () => {
    const touching = inter({ gestureActive: true, snap: { type: 'refLine', key: 'hips' } });
    const kept = rememberReference(touching, null);
    expect(kept).toBe('hips');
    expect(rememberReference(inter({ hover: 'none' }), kept)).toBe('hips');
    expect(traceOffer(inter({}), kept)).toBe('hips');
    expect(rememberReference(inter({ gestureActive: true }), kept)).toBeNull();
    expect(rememberReference(inter({ mode: 'body' }), kept)).toBeNull();
  });
});
