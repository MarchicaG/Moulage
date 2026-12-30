import type { DocumentRefusal, HistoryView, LinesView, PiecesView, AvatarView, InteractionView } from '../generated';
import { slug } from '../core/download';
import { strings } from '../strings';
import { documentEmpty } from './examplesLogic';
import { dialogLabels, shellErrorText } from './shellText';

/** The extension of a project file: `.mou` stays for the zip of M5. */
export const FILE_EXTENSION = '.mou.json';

/** The key of the automatic save in `localStorage`: the number changes only with an incompatible format of what is stored there. */
export const WORK_KEY = 'moulage.work.v1';

/** Wait this long after the last change before writing the work to the storage. */
export const AUTOSAVE_MS = 300;

/** The words for a refusal of `loadDocument`. */
export function refusalText(refusal: DocumentRefusal): string {
  return strings.file.refusal[refusal.type];
}

/** "progetto.mou.json" ("project.mou.json"), or the name of the garment in lower case without spaces or accents. */
export function fileName(title: string | null): string {
  return `${slug(title ?? '') || strings.file.defaultFileName}${FILE_EXTENSION}`;
}

/** The name shown to the user for a file picked: without the extension. */
export function displayName(fileName: string): string {
  return fileName.replace(/\.mou\.json$/i, '').replace(/\.json$/i, '');
}

/**
 * An empty document for "Nuovo", given to `openExample`: it takes lines, pieces and settings of
 * the cut from it and keeps the body (measurements and form) of the user; the measurements here
 * are only there to be a valid document and are not used. It has the mirror on, like a new
 * project (M3-T17): one draws half a garment.
 */
export const EMPTY_DOCUMENT = JSON.stringify({
  avatar: {
    base: 1,
    measurements: { height: 1590, bust: 920, underbust: 800, waist: 720, hips: 980, shoulders: 400, armLength: 460, rise: 290 },
    form: 1,
  },
  symmetry: true,
});

/** The parts of the state that make up the document: when one is a new object, the document changed. */
export interface DocumentParts {
  history: HistoryView;
  avatar: AvatarView;
  lines: LinesView;
  pieces: PiecesView;
}

export function documentParts(s: DocumentParts): DocumentParts {
  return { history: s.history, avatar: s.avatar, lines: s.lines, pieces: s.pieces };
}

/**
 * Whether the work goes to the storage now: the document is not the one saved last and no gesture
 * is open (not at every frame of a drag: when the finger is lifted).
 */
export function shouldAutosave(last: DocumentParts | null, now: DocumentParts, interaction: Pick<InteractionView, 'gestureActive'>): boolean {
  if (interaction.gestureActive) return false;
  if (last === null) return false;
  return last.history !== now.history || last.avatar !== now.avatar || last.lines !== now.lines || last.pieces !== now.pieces;
}

/** Resume at startup unless the address asks for something else (`?esempio=`) or turns it off (`?ripresa=no`). */
export function resumeAllowed(search: string): boolean {
  const q = new URLSearchParams(search);
  return !q.has('esempio') && q.get('ripresa') !== 'no';
}

/** `?specchio=0` starts with the Specchio off: for trials and e2e tests that draw both halves, as in the M2. */
export function mirrorOffFromUrl(search: string): boolean {
  return new URLSearchParams(search).get('specchio') === '0';
}

/** The part of `localStorage` that is used. */
export interface WorkStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** The work saved last time, or `null` (nothing there, or no storage). Never throws. */
export function readWork(storage: WorkStorage | null): string | null {
  try {
    const text = storage?.getItem(WORK_KEY) ?? null;
    return text === null || text === '' ? null : text;
  } catch {
    return null;
  }
}

/** Writes the work; `false` when the storage is missing, full or refuses (the program goes on without). */
export function writeWork(storage: WorkStorage | null, text: string): boolean {
  if (storage === null || text === '') return false;
  try {
    storage.setItem(WORK_KEY, text);
    return true;
  } catch {
    return false;
  }
}

/** The storage of the page, or `null` where the browser denies even looking at it. */
export function pageStorage(): WorkStorage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

/** Told, once for each user, that a bodice let down over the hips is cut wider than before (D220). */
const HEMS_KEY = 'mou.hems-widened';

/** Whether to say it now, for a garment just opened that has such a hem: the first time only, and never where nothing can be remembered. */
export function hemsNoticeDue(storage: WorkStorage | null): boolean {
  try {
    if (storage === null || storage.getItem(HEMS_KEY) !== null) return false;
    storage.setItem(HEMS_KEY, '1');
    return true;
  } catch {
    return false;
  }
}

/** "Nuovo" has something to throw away only when there are lines or pieces. */
export function canStartNew(lines: LinesView | null, pieces: PiecesView | null): boolean {
  return !documentEmpty(lines, pieces);
}

/** What the page uses of the desktop shell (`file_save`, `file_open`); the words are those of the catalog (`shellText.ts`). */
export interface Shell {
  /** `path: null` asks where; resolves to the path written, or `null` when the user cancels. */
  save(path: string | null, name: string, bytes: string): Promise<string | null>;
  /** The system picker: `[path, content]`, or `null` when the user cancels. */
  open(): Promise<[string, string] | null>;
  /** What the shell last saw of a file it gave (`null` if it never gave it): kept to tie the work to the file again after a restart. */
  stamp(path: string): Promise<ShellStamp | null>;
  /** After a restart: lets the shell rewrite `path` again, guarded by the `stamp` it reported before. */
  relink(path: string, stamp: ShellStamp): Promise<void>;
}

/** Opaque for the page: it keeps it and hands it back (`PageStamp` in `files.rs`). */
export interface ShellStamp {
  modified: string | null;
  len: number;
}

/**
 * The `kind` of a rejection of the shell: the variants of `Kind` in `apps/desktop/src-tauri/src/files.rs`
 * (snake_case). A test of that crate compares this list with the enum, so they cannot drift apart.
 */
export const SHELL_ERROR_KINDS = [
  'not_writable',
  'changed',
  'gone',
  'bad_path',
  'not_a_project',
  'too_large',
  'not_utf8',
  'bad_data',
  'io',
] as const;
export type ShellErrorKind = (typeof SHELL_ERROR_KINDS)[number];

/** The rejection of a shell command: `kind` and a sentence for the user. */
export interface ShellError {
  kind: ShellErrorKind;
  message: string;
}

export function asShellError(e: unknown): ShellError {
  if (typeof e === 'object' && e !== null) {
    const { kind, message, name, detail } = e as Record<string, unknown>;
    const known = SHELL_ERROR_KINDS.find((k) => k === kind);
    // A sentence that came with the error wins; the shell sends only the kind and the facts.
    if (typeof message === 'string' && message !== '') return { kind: known ?? 'io', message };
    if (known !== undefined) {
      const text = (v: unknown) => (typeof v === 'string' ? v : '');
      return { kind: known, message: shellErrorText(known, text(name), text(detail)) };
    }
  }
  return { kind: 'io', message: strings.file.shellFailed };
}

/** The shell of the desktop app, or `null` in a browser. It has no flag: only its internals tell. */
export function detectShell(w: unknown = globalThis): Shell | null {
  const invoke = (w as { __TAURI_INTERNALS__?: { invoke?: unknown } }).__TAURI_INTERNALS__?.invoke;
  if (typeof invoke !== 'function') return null;
  const call = invoke as (cmd: string, args?: object) => Promise<unknown>;
  return {
    save: (path, name, bytes) => call('file_save', { path, name, bytes, labels: dialogLabels(name.endsWith('.pdf') ? 'savePdf' : 'save') }) as Promise<string | null>,
    open: () => call('file_open', { labels: dialogLabels('open') }) as Promise<[string, string] | null>,
    stamp: (path) => call('file_stamp', { path }) as Promise<ShellStamp | null>,
    relink: async (path, stamp) => {
      await call('file_relink', { path, stamp });
    },
  };
}

/** Standard base64 of `bytes`, in blocks of a multiple of three so a big file does not overflow `btoa`. */
export function toBase64(bytes: Uint8Array): string {
  let out = '';
  const block = 3 * 8192;
  for (let i = 0; i < bytes.length; i += block) {
    out += btoa(String.fromCharCode(...bytes.subarray(i, i + block)));
  }
  return out;
}

/** The last part of a path, for the top bar. */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/**
 * The file the work is tied to in the shell: "Salva" rewrites it. The tie is the path and the `loaded`
 * of the history (`HistoryView.loaded`: the load the document comes from) at the moment of the load or
 * of the save. It holds only while the document shows that same `loaded`: an example, "Nuovo" or a file
 * opened change it, "Annulla" brings the old one back and the tie with it. Nothing is counted in the page.
 */
interface Binding {
  path: string;
  loaded: number;
}
let current: Binding | null = null;
const currentListeners = new Set<() => void>();
export const currentFile = {
  /** The raw binding: a stable value for `useSyncExternalStore`; ask `pathFor` what it means now. */
  get: (): Binding | null => current,
  /** The file to rewrite for the document that shows `loaded`, or `null`: then "Salva" asks where. */
  pathFor: (loaded: number): string | null => (current !== null && current.loaded === loaded ? current.path : null),
  subscribe(l: () => void): () => void {
    currentListeners.add(l);
    return () => currentListeners.delete(l);
  },
  /** Ties `path` to the document that shows `loaded`; `null` unties. */
  bind(path: string | null, loaded: number): void {
    const next = path === null ? null : { path, loaded };
    if (next === null ? current === null : current !== null && current.path === next.path && current.loaded === next.loaded) return;
    current = next;
    for (const l of currentListeners) l();
  },
};

/**
 * Where the document stands against the last file saved or loaded: the `step` of the history at that
 * moment (`HistoryView.step`: a new one at every edit, brought back by undo, so undoing to the saved
 * state clears the mark). `null`: nothing saved or loaded since "Nuovo" or the start.
 */
let savedStep: number | null = null;
const savedListeners = new Set<() => void>();
export const savedMark = {
  get: (): number | null => savedStep,
  subscribe(l: () => void): () => void {
    savedListeners.add(l);
    return () => savedListeners.delete(l);
  },
  set(step: number | null): void {
    if (step === savedStep) return;
    savedStep = step;
    for (const l of savedListeners) l();
  },
};

/** Work that would be lost: the document is not at the saved step; with nothing saved, only a document that has something in it. */
export function isUnsaved(saved: number | null, step: number, empty: boolean): boolean {
  return saved === null ? !empty : saved !== step;
}

/** What to tell after a document replaced another: nothing special, the way back, or the way back with a button when the old one was not saved. */
export function replacedNotice(
  wasEmpty: boolean,
  wasUnsaved: boolean,
  plain: string,
  withUndo: string,
  lost: string,
): { text: string; undo: boolean } {
  if (wasEmpty) return { text: plain, undo: false };
  return wasUnsaved ? { text: lost, undo: true } : { text: withUndo, undo: false };
}

/** The key of the link to the desktop file in `localStorage`, next to the work. */
export const LINK_KEY = 'moulage.link.v1';

/** The link to the file kept between runs: the path, the stamp of the shell and whether the document was at the saved state. */
export interface StoredLink {
  path: string;
  stamp: ShellStamp;
  clean: boolean;
}

export function readLink(storage: WorkStorage | null): StoredLink | null {
  try {
    const text = storage?.getItem(LINK_KEY) ?? null;
    if (text === null) return null;
    const v = JSON.parse(text) as Partial<StoredLink> | null;
    const st = v?.stamp;
    if (
      typeof v?.path === 'string' &&
      v.path !== '' &&
      typeof v.clean === 'boolean' &&
      typeof st === 'object' &&
      st !== null &&
      typeof st.len === 'number' &&
      (st.modified === null || typeof st.modified === 'string')
    ) {
      return { path: v.path, stamp: { modified: st.modified, len: st.len }, clean: v.clean };
    }
  } catch {
    // damaged: no link
  }
  return null;
}

/** `null` forgets the link (an empty text, which `readLink` takes for none). Never throws. */
export function writeLink(storage: WorkStorage | null, link: StoredLink | null): void {
  try {
    storage?.setItem(LINK_KEY, link === null ? '' : JSON.stringify(link));
  } catch {
    // storage full or denied: after a restart "Salva" asks where
  }
}
