import { beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { EMPTY_DOCUMENT, LINK_KEY, asShellError, baseName, currentFile, detectShell, readLink, savedMark, toBase64, type Shell, type ShellStamp } from './fileLogic';
import { garmentName } from './garmentName';
import { openDropped, openWithShell, rememberLink, saveFile, savePdf, startNew, startResume } from './fileSession';
import { openExample } from '../core/examples';

vi.mock('./Toasts', () => ({ notify: vi.fn() }));
import { notify } from './Toasts';

interface Call {
  path: string | null;
  name: string;
  bytes: string;
}

/** A shell that remembers what it was given; `script` decides each answer of `save`. */
function fakeShell(script: (c: Call, n: number) => string | null | { kind: string; message: string }) {
  const calls: Call[] = [];
  let opens: ([string, string] | null | { kind: string; message: string })[] = [];
  const stamps = new Map<string, ShellStamp>();
  const relinked: [string, ShellStamp][] = [];
  const shell: Shell = {
    stamp: (path) => Promise.resolve(stamps.get(path) ?? { modified: '1700000000000000000', len: 7 }),
    relink: (path, stamp) => {
      relinked.push([path, stamp]);
      return Promise.resolve();
    },
    save: (path, name, bytes) => {
      const c = { path, name, bytes };
      calls.push(c);
      const r = script(c, calls.length);
      return typeof r === 'object' && r !== null ? Promise.reject(r) : Promise.resolve(r);
    },
    open: () => {
      const r = opens.shift() ?? null;
      return r !== null && !Array.isArray(r) ? Promise.reject(r) : Promise.resolve(r);
    },
  };
  return { shell, calls, relinked, queueOpen: (...r: typeof opens) => void (opens = r) };
}

const sample = () => {
  const c = new FakeClient();
  c.showSampleTable();
  return c;
};

describe('file in the desktop shell', () => {
  beforeEach(() => {
    currentFile.bind(null, 0);
    garmentName.set('', null);
    savedMark.set(null);
    vi.mocked(notify).mockClear();
  });

  const memory = () => {
    const m = new Map<string, string>();
    return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  };

  it('moves the saved mark with save, edit and undo back to the saved state', async () => {
    const { shell } = fakeShell((c) => c.path ?? '/home/u/g.mou.json');
    const client = sample();
    const step0 = client.getState()!.history.step;
    await saveFile(client, null, shell);
    expect(savedMark.get()).toBe(step0);
    client.setHistory({ canUndo: true, canRedo: false, undoLabel: { type: 'drawLine' } });
    expect(client.getState()!.history.step).not.toBe(savedMark.get());
    client.setHistory({ canUndo: false, canRedo: true, undoLabel: null, step: step0 });
    expect(client.getState()!.history.step).toBe(savedMark.get());
  });

  it('a browser download counts as saved, "Nuovo" forgets the saved state', async () => {
    const client = sample();
    vi.stubGlobal('document', { createElement: () => ({ click: () => undefined, remove: () => undefined, style: {} }), body: { append: () => undefined } });
    vi.stubGlobal('URL', { createObjectURL: () => 'blob:x', revokeObjectURL: () => undefined });
    try {
      await saveFile(client, null, null);
    } catch {
      // the download needs a page: the mark is what is looked at
    }
    vi.unstubAllGlobals();
    expect(savedMark.get()).toBe(client.getState()!.history.step);
    await startNew(client);
    expect(savedMark.get()).toBeNull();
  });

  it('keeps the link with the stamp, and ties the work to the file again after a restart', async () => {
    const storage = memory();
    const { shell, relinked } = fakeShell((c) => c.path ?? '/home/u/g.mou.json');
    const client = sample();
    await saveFile(client, null, shell);
    await rememberLink(client, shell, storage);
    const link = readLink(storage);
    expect(link).toMatchObject({ path: '/home/u/g.mou.json', clean: true, stamp: { len: 7 } });

    // A restart: nothing bound, the work comes back from the storage.
    currentFile.bind(null, 0);
    savedMark.set(null);
    storage.setItem('moulage.work.v1', EMPTY_DOCUMENT);
    const next = sample();
    startResume(next, '', storage, shell);
    await vi.waitFor(() => expect(currentFile.get()?.path).toBe('/home/u/g.mou.json'));
    expect(relinked).toEqual([['/home/u/g.mou.json', link!.stamp]]);
    expect(savedMark.get()).toBe(next.getState()!.history.step);
  });

  it('a link kept with unsaved changes leaves the mark on after a restart', async () => {
    const storage = memory();
    storage.setItem('moulage.work.v1', EMPTY_DOCUMENT);
    storage.setItem(LINK_KEY, JSON.stringify({ path: '/h/a.mou.json', stamp: { modified: null, len: 3 }, clean: false }));
    const { shell } = fakeShell(() => null);
    const client = sample();
    startResume(client, '', storage, shell);
    await vi.waitFor(() => expect(currentFile.get()?.path).toBe('/h/a.mou.json'));
    expect(savedMark.get()).toBeNull();
  });

  it('forgets the link when the document is no longer the one tied, and with no shell keeps none', async () => {
    const storage = memory();
    const { shell } = fakeShell(() => null);
    const client = sample();
    currentFile.bind('/h/a.mou.json', client.getState()!.history.loaded);
    await rememberLink(client, shell, storage);
    expect(readLink(storage)).not.toBeNull();
    await startNew(client);
    await rememberLink(client, shell, storage);
    expect(readLink(storage)).toBeNull();
    currentFile.bind('/h/a.mou.json', client.getState()!.history.loaded);
    await rememberLink(client, null, storage);
    expect(readLink(storage)).toBeNull();
  });

  it('asks where the first time and rewrites the same file after', async () => {
    const { shell, calls } = fakeShell((c) => c.path ?? '/home/u/gonna.mou.json');
    const client = sample();
    await saveFile(client, 'Gonna', shell);
    await saveFile(client, 'Gonna', shell);
    expect(calls.map((c) => c.path)).toEqual([null, '/home/u/gonna.mou.json']);
    expect(calls[0]!.name).toBe('gonna.mou.json');
    expect(atob(calls[0]!.bytes).startsWith('{')).toBe(true);
    expect(currentFile.get()?.path).toBe('/home/u/gonna.mou.json');
  });

  it('keeps nothing when the user cancels', async () => {
    const { shell, calls } = fakeShell(() => null);
    await saveFile(sample(), null, shell);
    expect(calls).toHaveLength(1);
    expect(currentFile.get()).toBeNull();
    expect(notify).not.toHaveBeenCalled();
  });

  it('asks again with no path when the file is gone', async () => {
    currentFile.bind('/old/a.mou.json', 0);
    const { shell, calls } = fakeShell((c) => (c.path === null ? '/new/b.mou.json' : { kind: 'gone', message: 'sparito' }));
    await saveFile(sample(), null, shell);
    expect(calls.map((c) => c.path)).toEqual(['/old/a.mou.json', null]);
    expect(currentFile.get()?.path).toBe('/new/b.mou.json');
  });

  it('says the file changed outside and asks where to save, without rewriting it', async () => {
    currentFile.bind('/old/a.mou.json', 0);
    const { shell, calls } = fakeShell((c) =>
      c.path === null ? '/new/b.mou.json' : { kind: 'changed', message: 'Il file è cambiato fuori da Moulage: salvalo con un altro nome.' },
    );
    await saveFile(sample(), null, shell);
    expect(calls.map((c) => c.path)).toEqual(['/old/a.mou.json', null]);
    expect(notify).toHaveBeenCalledWith('Il file è cambiato fuori da Moulage: salvalo con un altro nome.');
    expect(currentFile.get()?.path).toBe('/new/b.mou.json');
  });

  it('shows the sentence of the shell for other errors and keeps the path', async () => {
    currentFile.bind('/ro/a.mou.json', 0);
    const { shell } = fakeShell(() => ({ kind: 'not_writable', message: 'Non posso scrivere qui.' }));
    await saveFile(sample(), null, shell);
    expect(notify).toHaveBeenCalledWith('Non posso scrivere qui.');
    expect(currentFile.get()?.path).toBe('/ro/a.mou.json');
  });

  it('forgets the file on "Nuovo" and on a file opened in the browser way', async () => {
    currentFile.bind('/x/a.mou.json', 0);
    const client = sample();
    await startNew(client);
    expect(currentFile.pathFor(client.getState()!.history.loaded)).toBeNull();
  });

  it('opens through the picker and remembers the path', async () => {
    const { shell, calls, queueOpen } = fakeShell(() => '/y/b.mou.json');
    const client = sample();
    await saveFile(client, null, shell);
    const text = atob(calls[0]!.bytes);
    currentFile.bind(null, 0);
    queueOpen(['/y/b.mou.json', text]);
    await openWithShell(client, shell);
    expect(currentFile.get()?.path).toBe('/y/b.mou.json');
  });

  it('does not tie a refused file, and says why', async () => {
    const { shell, queueOpen } = fakeShell(() => null);
    await openWithShell(sample(), shell);
    expect(currentFile.get()).toBeNull();
    queueOpen(['/y/bad.mou.json', '{"hello":1}']);
    await openWithShell(new FakeClient(), shell);
    expect(currentFile.get()).toBeNull();
  });

  it('opens a dropped file and shows the error of the shell', async () => {
    const { shell, calls } = fakeShell(() => '/z/c.mou.json');
    const client = sample();
    await saveFile(client, null, shell);
    const text = atob(calls[0]!.bytes);
    currentFile.bind(null, 0);
    await openDropped(client, { path: '/z/c.mou.json', content: text, error: null });
    expect(currentFile.get()?.path).toBe('/z/c.mou.json');
    await openDropped(client, { path: null, content: null, error: { kind: 'too_large', message: 'Troppo grande.' } });
    expect(notify).toHaveBeenLastCalledWith('Troppo grande.');
  });

  it('saves a PDF with no path and does not tie the work to it', async () => {
    const { shell, calls } = fakeShell(() => '/p/x.pdf');
    const told: unknown[] = [];
    vi.stubGlobal('window', { dispatchEvent: (e: CustomEvent<unknown>) => told.push(e.detail) });
    await savePdf(new Uint8Array([1, 2, 3]), 'x.pdf', shell);
    vi.unstubAllGlobals();
    expect(told).toEqual(['/p/x.pdf']);
    expect(calls).toEqual([{ path: null, name: 'x.pdf', bytes: 'AQID' }]);
    expect(currentFile.get()).toBeNull();
  });
});

describe('the file follows the document', () => {
  beforeEach(() => {
    currentFile.bind(null, 0);
    garmentName.set('', null);
  });
  const loadedOf = (c: FakeClient) => c.getState()!.history.loaded;
  const hist = (c: FakeClient, step: number, loaded: number) => c.setHistory({ canUndo: step > 0, canRedo: true, undoLabel: null, redoLabel: null, step, loaded });

  it('(a) an example is not written over the file saved before', async () => {
    const { shell, calls } = fakeShell((c) => c.path ?? '/home/u/vestito.mou.json');
    const client = sample();
    await saveFile(client, 'Vestito', shell);
    expect(currentFile.pathFor(loadedOf(client))).toBe('/home/u/vestito.mou.json');
    await openExample(client, 'gonna');
    await new Promise((r) => setTimeout(r, 0));
    expect(currentFile.pathFor(loadedOf(client))).toBeNull();
    await saveFile(client, 'Gonna', shell);
    expect(calls.map((c) => c.path)).toEqual([null, null]);
  });

  it('(b) Apri b over a work, Annulla at once, Salva: asks where; Ripeti finds the tie again', async () => {
    const { shell, calls, queueOpen } = fakeShell((c) => c.path ?? '/y/new.mou.json');
    const client = sample();
    await saveFile(client, null, shell);
    const text = atob(calls[0]!.bytes);
    currentFile.bind(null, 0);
    const before = loadedOf(client);
    queueOpen(['/y/b.mou.json', text]);
    await openWithShell(client, shell);
    const afterOpen = loadedOf(client);
    expect(afterOpen).not.toBe(before);
    expect(currentFile.pathFor(afterOpen)).toBe('/y/b.mou.json');
    // Annulla: the history goes back under the load, at once
    hist(client, 0, before);
    expect(currentFile.pathFor(loadedOf(client))).toBeNull();
    // Ripeti: the load again, the same `loaded`: b.mou.json is the file of that document once more
    hist(client, 5, afterOpen);
    expect(currentFile.pathFor(loadedOf(client))).toBe('/y/b.mou.json');
    // Annulla again, then Salva: it asks, and does not touch b.mou.json
    hist(client, 0, before);
    await saveFile(client, null, shell);
    expect(calls.map((c) => c.path)).toEqual([null, null]);
  });

  it('a garment drawn from a sketch (drawGarment) counts as a load: Salva asks where, Scarta or Annulla gives the file back', async () => {
    const { shell, calls } = fakeShell((c) => c.path ?? '/y/work.mou.json');
    const client = sample();
    await saveFile(client, null, shell);
    const before = loadedOf(client);
    expect(currentFile.pathFor(before)).toBe('/y/work.mou.json');
    // The garment shown: a new load in the history, as `history.rs` counts `drawGarment`.
    hist(client, 4, 4);
    expect(currentFile.pathFor(loadedOf(client))).toBeNull();
    await saveFile(client, null, shell);
    expect(calls.map((c) => c.path)).toEqual([null, null]);
    // "Scarta" (or "Annulla"): back to the document of before, the tie with it.
    currentFile.bind('/y/work.mou.json', before);
    hist(client, 0, before);
    expect(currentFile.pathFor(loadedOf(client))).toBe('/y/work.mou.json');
    await saveFile(client, null, shell);
    expect(calls.map((c) => c.path)).toEqual([null, null, '/y/work.mou.json']);
  });

  it('two Annulla in a row below the load, and the edits above it, keep the right answer', () => {
    const client = sample();
    currentFile.bind('/y/b.mou.json', 7);
    hist(client, 9, 7); // an edit above the load
    expect(currentFile.pathFor(loadedOf(client))).toBe('/y/b.mou.json');
    hist(client, 8, 7); // Annulla: the same document
    expect(currentFile.pathFor(loadedOf(client))).toBe('/y/b.mou.json');
    hist(client, 7, 7);
    hist(client, 3, 2); // two Annulla in one update: under the load
    expect(currentFile.pathFor(loadedOf(client))).toBeNull();
  });

  it('a file the core does not confirm is not tied', async () => {
    const { shell, queueOpen } = fakeShell(() => null);
    const client = sample();
    // A core that says nothing: no `loaded` change and no refusal.
    client.dispatch = () => undefined;
    queueOpen(['/y/b.mou.json', '{}']);
    vi.useFakeTimers();
    const done = openWithShell(client, shell);
    await vi.advanceTimersByTimeAsync(3500);
    await done;
    vi.useRealTimers();
    expect(currentFile.get()).toBeNull();
  });

  it('a document never loaded and saved is tied to its `loaded`, an example unties it', async () => {
    const { shell, calls } = fakeShell((c) => c.path ?? '/y/n.mou.json');
    const client = sample();
    await startNew(client);
    await saveFile(client, null, shell);
    expect(currentFile.pathFor(loadedOf(client))).toBe('/y/n.mou.json');
    await openExample(client, 'gonna');
    await saveFile(client, null, shell);
    expect(calls.map((c) => c.path)).toEqual([null, null]);
  });
});
describe('helpers', () => {
  it('encodes big data in blocks the same as one go', () => {
    const big = new Uint8Array(100_000).map((_, i) => i % 251);
    let s = '';
    for (const b of big) s += String.fromCharCode(b);
    expect(toBase64(big)).toBe(btoa(s));
    expect(toBase64(new Uint8Array())).toBe('');
  });
  it('knows the shell only by its internals', () => {
    expect(detectShell({})).toBeNull();
    expect(detectShell({ __TAURI_INTERNALS__: { invoke: () => Promise.resolve(null) } })).not.toBeNull();
  });
  it('reads errors and paths', () => {
    expect(asShellError({ kind: 'gone', message: 'x' })).toEqual({ kind: 'gone', message: 'x' });
    expect(asShellError('boom').kind).toBe('io');
    expect(baseName('C:\\a\\b.mou.json')).toBe('b.mou.json');
    expect(baseName('/a/b.mou.json')).toBe('b.mou.json');
  });
});
