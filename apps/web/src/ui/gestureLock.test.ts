import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { LinesBarView } from './LinesBar';
import { clientGestureLocked, isGestureLocked } from './gestureLock';

describe('gesture lock', () => {
  it('is on only while a pointer gesture is open', () => {
    expect(isGestureLocked(null)).toBe(false);
    expect(isGestureLocked({ gestureActive: false })).toBe(false);
    expect(isGestureLocked({ gestureActive: true })).toBe(true);
  });

  it('reads the live state of the client', () => {
    const at = (gestureActive: boolean) => ({ getState: () => ({ interaction: { gestureActive } }) as never });
    expect(clientGestureLocked(at(true))).toBe(true);
    expect(clientGestureLocked(at(false))).toBe(false);
    expect(clientGestureLocked({ getState: () => null })).toBe(false);
  });

  it('the lines bar disables kind and delete, and keeps its buttons', () => {
    const html = (locked: boolean) =>
      renderToStaticMarkup(
        createElement(LinesBarView, { state: { type: 'curve', kind: 'spline', length: '1 cm', hem: null, inner: null }, onKind: () => {}, onDelete: () => {}, locked }),
      );
    expect(html(false)).not.toContain('disabled');
    const h = html(true);
    expect(h.match(/disabled=""/g)).toHaveLength(3);
    for (const id of ['ctx-kind-spline', 'ctx-kind-geodesic', 'ctx-delete']) expect(h).toContain(id);
  });
});
