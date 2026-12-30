import type { CoreClient } from '../core/client';
import type { InputHub } from './pointer';

/** `true` when the key goes to a text field and must not become a shortcut. */
function isTextEntry(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return true;
  if (el instanceof HTMLInputElement) {
    return !['range', 'checkbox', 'radio', 'button', 'submit', 'reset'].includes(el.type);
  }
  return false;
}

export interface KeyEventLike {
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  readonly altKey: boolean;
  readonly repeat: boolean;
}

/** What a key press asks for, decided without the DOM. `null`: not a shortcut. */
export type Shortcut = 'undo' | 'redo' | 'delete' | 'escape' | 'perf';

export function shortcutOf(e: KeyEventLike): Shortcut | null {
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key.toLowerCase();
  if (mod && !e.altKey) {
    if (key === 'z') return e.shiftKey ? 'redo' : 'undo';
    if (key === 'y' && !e.shiftKey) return 'redo'; // Windows convention
    return null;
  }
  if (e.altKey || e.shiftKey) return null;
  if (e.key === 'Delete' || e.key === 'Backspace') return 'delete';
  if (e.key === 'Escape') return 'escape';
  if (key === 'p' && !e.repeat) return 'perf';
  return null;
}

/**
 * Cmd/Ctrl+Z, Shift+Cmd/Ctrl+Z (also Ctrl+Y), Delete, Esc, and P for the timings overlay.
 * Esc cancels the open pointer gesture, or else clears the selection.
 */
export function attachKeyboard(client: CoreClient, hub: InputHub): () => void {
  const onKeyDown = (e: KeyboardEvent): void => {
    if (e.defaultPrevented || isTextEntry(e.target)) return;
    const shortcut = shortcutOf(e);
    if (shortcut === null) return;
    const state = client.getState();
    if (state === null || client.getFailure() !== null) return;

    switch (shortcut) {
      case 'undo':
      case 'redo':
        e.preventDefault();
        // Not in the middle of a drag: the history would move under the user's finger.
        if (hub.controller.active) return;
        if (shortcut === 'undo' ? state.history.canUndo : state.history.canRedo) client.dispatch({ type: shortcut });
        return;
      case 'delete':
        if (state.interaction.selection === null) return;
        e.preventDefault();
        if (hub.controller.active) return;
        client.dispatch({ type: 'deleteSelection', gesture: client.beginGesture() });
        return;
      case 'escape':
        if (hub.escape()) {
          e.preventDefault();
        } else if (state.interaction.selection !== null && !(e.target instanceof HTMLInputElement)) {
          client.dispatch({ type: 'deselect' });
        }
        return;
      case 'perf':
        client.dispatch({ type: 'setPerfOverlay', enabled: !state.perf.enabled });
        return;
    }
  };
  window.addEventListener('keydown', onKeyDown);
  return () => window.removeEventListener('keydown', onKeyDown);
}
