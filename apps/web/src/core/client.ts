import type { Command, Event, GestureId, UiUpdate } from '../generated';

/** UI state derived from the generated `UiUpdate`: every section, never optional. */
export type SectionKey = Exclude<keyof UiUpdate, 'revision' | 'events'>;
export type UiState = { [K in SectionKey]: NonNullable<UiUpdate[K]> };

/**
 * The only point of contact between the UI and the core (D13). Moving the core to a worker
 * or behind Tauri IPC only changes the implementation.
 */
export interface CoreClient {
  /** Queues a command; never returns a result (D7). */
  dispatch(cmd: Command): void;
  subscribe(listener: () => void): () => void;
  /** `null` until the first full update has arrived. */
  getState(): UiState | null;
  /**
   * The geometry buffer of the pattern table (D40): `x, y` pairs in mm, x to the right and y
   * downwards, indexed by the `Span`s of `state.pattern` (point `i` at `2i`, `2i + 1`). It is
   * always the buffer of `state.pattern.revision`: a new array object exactly when that revision
   * changes, so it can be a memo key. Never modify it. Empty before the first update.
   */
  getPatternGeometry(): Float32Array;
  /**
   * The PDF of the last `exportPdf` (D40, second binary channel), announced by the event
   * `exportReady` with its `bytes` and `pages`. Handed over once: the core releases it, and a
   * second call gives an empty array until the next export. Take it in the `onEvent` listener
   * of `exportReady` (or later), never before the event.
   */
  takeExport(): Uint8Array;
  /**
   * The project file of the last `saveDocument` (D47, `name.mou.json`), announced by the event
   * `documentReady`. Handed over once, like `takeExport`: a second call gives `''` until the
   * next save. `loadDocument` opens it again.
   */
  takeDocument(): string;
  /** Revision of the last update applied to the state (-1 before the first). */
  getRevision(): number;
  /** Why the app can no longer work (the frame loop threw), or `null`. Notifies `subscribe`rs. */
  getFailure(): string | null;
  /** A new gesture id (D7: ids are assigned by the client, never reused). */
  beginGesture(): GestureId;
  /**
   * Registers a callback that runs right before the core's `frame()`, in the same animation
   * frame. The input hub sends its coalesced moves from here, so a pointer move reaches the core
   * in the frame it happened and not in the next one.
   */
  beforeFrame(listener: () => void): () => void;
  onEvent(listener: (e: Event) => void): () => void;
  resize(widthPx: number, heightPx: number, scale: number): void;
  destroy(): void;
}
