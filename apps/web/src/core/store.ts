import type { Event, UiUpdate } from '../generated';
import type { SectionKey, UiState } from './client';

// A section added to `UiUpdate` and missing here (or extra) fails the typecheck.
const SECTION_KEYS = {
  history: true,
  avatar: true,
  lines: true,
  pieces: true,
  pattern: true,
  interaction: true,
  anchors: true,
  drape: true,
  guide: true,
  sizes: true,
  sketch: true,
  perf: true,
  system: true,
} as const satisfies Record<
  SectionKey,
  true
>;
const SECTIONS = Object.keys(SECTION_KEYS) as SectionKey[];

/** Small external store: merges core updates, replacing only the sections that changed. */
export class Store {
  private state: Partial<UiState> = {};
  private snapshot: UiState | null = null;
  private revision = -1;
  private failure: string | null = null;
  private listeners = new Set<() => void>();
  private eventListeners = new Set<(e: Event) => void>();

  /** Applies an update. Returns false (and does nothing) when `revision` does not grow. */
  apply(update: UiUpdate): boolean {
    if (update.revision <= this.revision) return false;
    this.revision = update.revision;

    let changed = false;
    const next: Partial<UiState> = { ...this.state };
    for (const key of SECTIONS) {
      const section = update[key];
      if (section !== undefined) {
        (next as Record<string, unknown>)[key] = section;
        changed = true;
      }
    }
    if (changed) {
      this.state = next;
      this.snapshot = SECTIONS.every((k) => next[k] !== undefined) ? (next as UiState) : null;
    }
    for (const e of update.events) for (const l of [...this.eventListeners]) l(e);
    if (changed) for (const l of [...this.listeners]) l();
    return true;
  }

  getState = (): UiState | null => this.snapshot;

  /** Records a fatal failure of the frame loop and notifies subscribers. */
  fail(message: string): void {
    if (this.failure !== null) return;
    this.failure = message;
    for (const l of [...this.listeners]) l();
  }

  getFailure = (): string | null => this.failure;

  /** Revision of the last applied update (-1 before the first). */
  getRevision = (): number => this.revision;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  onEvent = (listener: (e: Event) => void): (() => void) => {
    this.eventListeners.add(listener);
    return () => this.eventListeners.delete(listener);
  };
}
