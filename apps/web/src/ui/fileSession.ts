import type { DocumentRefusal } from '../generated';
import type { CoreClient } from '../core/client';
import { downloadBytes } from '../core/download';
import { documentEmpty } from './examplesLogic';
import {
  AUTOSAVE_MS,
  EMPTY_DOCUMENT,
  asShellError,
  baseName,
  currentFile,
  detectShell,
  toBase64,
  type Shell,
  displayName,
  documentParts,
  fileName,
  isUnsaved,
  replacedNotice,
  pageStorage,
  readLink,
  savedMark,
  writeLink,
  readWork,
  resumeAllowed,
  shouldAutosave,
  writeWork,
  type DocumentParts,
  type WorkStorage,
} from './fileLogic';
import { garmentName } from './garmentName';
import { notify } from './Toasts';
import { strings } from '../strings';

// One request at a time: the file of `saveDocument` is handed over once.
let queue: Promise<unknown> = Promise.resolve();

/** The project file as the core writes it (`saveDocument`, `documentReady`, `takeDocument`). */
export function requestDocument(client: CoreClient, timeoutMs = 3000): Promise<string> {
  const run = () =>
    new Promise<string>((resolve, reject) => {
      const done = (f: () => void) => {
        off();
        clearTimeout(timer);
        f();
      };
      const off = client.onEvent((e) => {
        if (e.type === 'documentReady') done(() => resolve(client.takeDocument()));
      });
      const timer = setTimeout(() => done(() => reject(new Error('no answer to saveDocument'))), timeoutMs);
      client.dispatch({ type: 'saveDocument' });
    });
  const next = queue.then(run, run);
  queue = next.catch(() => undefined);
  return next;
}

/** Runs a shell command; a failure says its sentence in a notice and gives `undefined`. */
async function viaShell<T>(run: () => Promise<T>): Promise<T | undefined | { gone: true }> {
  try {
    return await run();
  } catch (e) {
    const err = asShellError(e);
    if (err.kind === 'gone') return { gone: true };
    if (err.kind === 'changed') {
      // Someone else wrote the file: say it, and ask where to save instead of rewriting it.
      notify(err.message);
      return { gone: true };
    }
    notify(err.message);
    return undefined;
  }
}

/** Writes through the shell: the first time the system asks where, then the same file; a file that is gone or changed outside asks again. */
async function shellSave(shell: Shell, name: string, bytes: Uint8Array, loaded: number): Promise<string | null | undefined> {
  const b64 = toBase64(bytes);
  let r = await viaShell(() => shell.save(currentFile.pathFor(loaded), name, b64));
  if (typeof r === 'object' && r !== null && 'gone' in r) {
    currentFile.bind(null, loaded);
    r = await viaShell(() => shell.save(null, name, b64));
    if (typeof r === 'object' && r !== null) return undefined; // gone again: nothing more to try
  }
  return r as string | null | undefined;
}

/**
 * "Salva": in the shell the file is rewritten (the first time, or when the document is no longer the one the
 * file was tied to, the user chooses where); in a browser it goes to the downloads.
 */
export async function saveFile(client: CoreClient, title: string | null = null, shell: Shell | null = detectShell()): Promise<void> {
  // The document the text is of: the tie to a file holds only for this `loaded`.
  const loaded = client.getState()?.history.loaded ?? 0;
  // And the step the text is of: edits during the write leave the document unsaved.
  const step = client.getState()?.history.step ?? 0;
  let text: string;
  try {
    text = await requestDocument(client);
  } catch (e) {
    console.warn('save failed', e);
    notify(strings.file.saveFailed);
    return;
  }
  const bytes = new TextEncoder().encode(text);
  const name = fileName(title);
  if (shell === null) {
    downloadBytes(bytes, name, 'application/json');
    // In a browser the download is the saved copy: the mark clears (the page cannot know more).
    savedMark.set(step);
    return;
  }
  const path = await shellSave(shell, name, bytes, loaded);
  if (typeof path === 'string') {
    currentFile.bind(path, loaded);
    savedMark.set(step);
    await rememberLink(client, shell);
    notify(strings.file.saved(path));
  }
}

/** A PDF goes where the user chooses (shell) or to the downloads (browser). Never ties the work to a file. */
export async function savePdf(bytes: Uint8Array, name: string, shell: Shell | null = detectShell()): Promise<void> {
  if (shell === null) {
    downloadBytes(bytes, name);
    return;
  }
  const r = await viaShell(() => shell.save(null, name, toBase64(bytes)));
  if (typeof r === 'string') window.dispatchEvent(new CustomEvent('mou:saved', { detail: r }));
  else if (typeof r === 'object' && r !== null) notify(strings.file.shellFailed);
}

/** What came of a load: the core's refusal, or the `loaded` it confirmed; both `null` when it said nothing in time. */
export interface LoadResult {
  refused: DocumentRefusal | null;
  loaded: number | null;
  /** The `history.step` right after the load, `null` with `loaded`. */
  step: number | null;
}

/**
 * Sends a document and waits for the core: a refusal (the words are those of the toast) or the confirmation, which
 * is a new `history.loaded`. Silence is not a yes: after `waitMs` the result is "unknown" and nothing is tied.
 */
export function loadText(client: CoreClient, command: 'loadDocument' | 'openExample', json: string, waitMs = 3000): Promise<LoadResult> {
  return new Promise((resolve) => {
    const before = client.getState()?.history.loaded ?? 0;
    const finish = (r: LoadResult) => {
      off();
      offState();
      clearTimeout(timer);
      resolve(r);
    };
    const off = client.onEvent((e) => {
      if (e.type === 'commandRejected' && e.reason === 'invalidDocument') finish({ refused: e.document ?? { type: 'invalid' }, loaded: null, step: null });
    });
    const offState = client.subscribe(() => {
      const h = client.getState()?.history;
      if (h !== undefined && h.loaded !== before) finish({ refused: null, loaded: h.loaded, step: h.step });
    });
    const timer = setTimeout(() => finish({ refused: null, loaded: null, step: null }), waitMs);
    client.dispatch({ type: command, json });
  });
}

/** The document now has work that no file holds. */
export function unsavedNow(client: CoreClient): boolean {
  const s = client.getState();
  if (s === null) return false;
  return isUnsaved(savedMark.get(), s.history.step, documentEmpty(s.lines, s.pieces));
}

/** Tells that a document replaced another; when the old one was not saved, with an "Annulla" that brings it back. */
export function noticeReplaced(client: CoreClient, wasEmpty: boolean, wasUnsaved: boolean, plain: string, withUndo: string): void {
  const n = replacedNotice(wasEmpty, wasUnsaved, plain, withUndo, strings.replacedUnsaved);
  notify(n.text, n.undo ? { label: strings.undoAction, run: () => client.dispatch({ type: 'undo' }) } : undefined);
}

function emptyNow(client: CoreClient): boolean {
  const s = client.getState();
  return documentEmpty(s?.lines ?? null, s?.pieces ?? null);
}

/** Loads the text of a project as one undo step. `path` is the file the shell read it from (`null`: a browser, which has none). */
export async function openText(client: CoreClient, fileNameOrPath: string, text: string, path: string | null): Promise<boolean> {
  const wasEmpty = emptyNow(client);
  const wasUnsaved = unsavedNow(client);
  const { refused, loaded, step } = await loadText(client, 'loadDocument', text);
  if (refused !== null) return false; // the toast of the core's refusal says why
  if (loaded === null) return false; // the core did not confirm: nothing is tied to the file
  // What was just read is the saved state, from a browser too.
  savedMark.set(step);
  if (path !== null) {
    currentFile.bind(path, loaded);
    await rememberLink(client, detectShell());
  }
  const base = baseName(fileNameOrPath);
  garmentName.proposeFrom(base);
  const name = displayName(base);
  noticeReplaced(client, wasEmpty, wasUnsaved, strings.file.opened(name), strings.file.openedUndo(name));
  return true;
}

/** "Apri" in a browser: reads the file and loads it; one undo step, and a notice that says so when something was there. */
export async function openFile(client: CoreClient, file: File): Promise<void> {
  let text: string;
  try {
    text = await file.text();
  } catch {
    notify(strings.file.refusal.invalid);
    return;
  }
  await openText(client, file.name, text, null);
}

/** "Apri" in the shell: the system picker, then the same as a browser. */
export async function openWithShell(client: CoreClient, shell: Shell): Promise<void> {
  const r = await viaShell(() => shell.open());
  if (r === undefined || r === null) return;
  if ('gone' in r) {
    notify(strings.file.shellFailed);
    return;
  }
  await openText(client, r[0], r[1], r[0]);
}

/** A file dropped on the shell window (`mou:open`): the shell has read it or says why not. */
export async function openDropped(client: CoreClient, detail: unknown): Promise<void> {
  const d = (detail ?? {}) as { path?: unknown; content?: unknown; error?: unknown };
  if (d.error !== undefined && d.error !== null) {
    notify(asShellError(d.error).message);
    return;
  }
  if (typeof d.path === 'string' && typeof d.content === 'string') await openText(client, d.path, d.content, d.path);
}

/** "Nuovo": an empty document on the body of the user, one undo step. */
export async function startNew(client: CoreClient): Promise<void> {
  if (emptyNow(client)) return;
  const wasUnsaved = unsavedNow(client);
  const { refused } = await loadText(client, 'openExample', EMPTY_DOCUMENT);
  if (refused === null) {
    savedMark.set(null); // nothing saved for this one yet
    garmentName.set('');
    noticeReplaced(client, false, wasUnsaved, strings.file.started, strings.file.started);
  }
}

/**
 * The work goes to the storage a moment after the document changes, when no gesture is open.
 * Without a storage (or when it is full) nothing happens. Returns the way to stop.
 */
export function startAutosave(client: CoreClient, storage: WorkStorage | null = pageStorage(), delayMs = AUTOSAVE_MS): () => void {
  if (storage === null) return () => undefined;
  let last: DocumentParts | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    timer = undefined;
    void rememberLink(client, detectShell(), storage);
    requestDocument(client).then(
      (text) => void writeWork(storage, text),
      () => undefined,
    );
  };
  const off = client.subscribe(() => {
    const s = client.getState();
    if (s === null) return;
    const now = documentParts(s);
    if (last === null) {
      last = now;
      return;
    }
    if (!shouldAutosave(last, now, s.interaction)) return;
    last = now;
    clearTimeout(timer);
    timer = setTimeout(flush, delayMs);
  });
  return () => {
    off();
    clearTimeout(timer);
  };
}

/**
 * Keeps the tie to the desktop file next to the work, so after a restart "Salva" rewrites it again.
 * The tie holds only for the document it was made for (as `currentFile.pathFor`); otherwise it is forgotten.
 * Not in a browser. Never throws.
 */
export async function rememberLink(client: CoreClient, shell: Shell | null, storage: WorkStorage | null = pageStorage()): Promise<void> {
  if (shell === null || storage === null) return;
  try {
    const s = client.getState();
    const path = currentFile.pathFor(s?.history.loaded ?? 0);
    if (s === null || path === null) {
      writeLink(storage, null);
      return;
    }
    const stamp = await shell.stamp(path);
    if (stamp === null) {
      writeLink(storage, null);
      return;
    }
    const clean = !isUnsaved(savedMark.get(), s.history.step, documentEmpty(s.lines, s.pieces));
    writeLink(storage, { path, stamp, clean });
  } catch {
    writeLink(storage, null);
  }
}

/** At resume: ties the work again to the file it was tied to; the shell still refuses a file changed meanwhile. */
async function relinkFile(shell: Shell | null, storage: WorkStorage | null, loaded: number, step: number | null): Promise<void> {
  const link = readLink(storage);
  if (shell === null || link === null) return;
  try {
    await shell.relink(link.path, link.stamp);
  } catch {
    writeLink(storage, null);
    return;
  }
  currentFile.bind(link.path, loaded);
  savedMark.set(link.clean ? step : null);
}

/** What the page knows about the resume at startup. */
export interface ResumeState {
  /** The history the document had right after the resume: the line shows while it is still that one. */
  history: object | null;
}

let resume: ResumeState = { history: null };
const listeners = new Set<() => void>();
export const resumeStore = {
  get: () => resume,
  subscribe(l: () => void): () => void {
    listeners.add(l);
    return () => listeners.delete(l);
  },
};
function setResume(next: ResumeState): void {
  resume = next;
  for (const l of listeners) l();
}

/**
 * At startup: opens the work saved last time, if there is one. A document the core refuses
 * does not stop anything: the program starts empty and says so.
 */
export function startResume(client: CoreClient, search: string, storage: WorkStorage | null = pageStorage(), shell: Shell | null = detectShell()): void {
  if (!resumeAllowed(search)) return;
  garmentName.restore(storage);
  const text = readWork(storage);
  if (text === null) return;
  void loadText(client, 'loadDocument', text).then(({ refused, loaded, step }) => {
    if (refused !== null) {
      notify(strings.file.resumeRefused);
      return;
    }
    if (loaded !== null) void relinkFile(shell, storage, loaded, step);
    // The state of the document after the load: the line stays until something else changes it.
    const take = () => {
      const h = client.getState()?.history;
      if (h?.undoLabel?.type === 'loadDocument') {
        setResume({ history: h });
        return true;
      }
      return false;
    };
    if (!take()) {
      const off = client.subscribe(() => {
        if (take()) off();
      });
      setTimeout(off, 2000);
    }
  });
}
