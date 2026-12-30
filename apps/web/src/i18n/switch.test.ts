import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Lang, Mode } from '../generated';

// Rendered to text: a store is only read, also where a component has no reading for the server.
vi.mock('react', async (original) => ({ ...(await original<typeof import('react')>()), useSyncExternalStore: (_: unknown, read: () => unknown) => read() }));

const MODES: readonly Mode[] = ['body', 'lines', 'pieces', 'pattern'];

/** The app with its own modules, started with `?lang=` as a visit is. */
async function visit(lang: Lang) {
  vi.resetModules();
  vi.stubGlobal('window', { location: { search: `?lang=${lang}` }, localStorage: { getItem: () => null, setItem: () => undefined } });
  const { App } = await import('../App');
  const { CoreProvider } = await import('../core/react');
  const { FakeClient } = await import('../core/fakeClient');
  const { setLanguage } = await import('.');
  const client = new FakeClient();
  client.showSampleTable();
  const screens = () =>
    MODES.map((mode) => {
      client.dispatch({ type: 'setMode', mode });
      const html = renderToStaticMarkup(createElement(CoreProvider, { client, children: createElement(App, { canvas: {} as HTMLCanvasElement }) }));
      // One tag for each entry, without the revision of the update: a failure shows the text that differs.
      return html.replace(/rev\. \d+/, 'rev.').split('<');
    });
  return { screens, setLanguage };
}

describe('the switch of the language', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  // A module that keeps a piece of the catalog in a constant would stay in the language it was loaded in.
  it.each([['it', 'en'], ['en', 'it']] as const)('from %s to %s gives the screens of a fresh start', async (from, to) => {
    const fresh = (await visit(to)).screens();
    const app = await visit(from);
    const before = app.screens();
    app.setLanguage(to);
    const after = app.screens();
    MODES.forEach((mode, i) => {
      expect(after[i], mode).toEqual(fresh[i]);
      expect(after[i], mode).not.toEqual(before[i]);
    });
  });
});
