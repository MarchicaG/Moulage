import type { InteractionView } from '../generated';
import type { CoreClient } from '../core/client';
import { useCoreSlice } from '../core/react';

/** `true` while a pointer gesture is open: history, sizes, measures and line edits must wait for its end. */
export function isGestureLocked(interaction: Pick<InteractionView, 'gestureActive'> | null): boolean {
  return interaction?.gestureActive === true;
}

/** The same check on the live state, for handlers that run before React has re-rendered. */
export function clientGestureLocked(client: Pick<CoreClient, 'getState'>): boolean {
  return isGestureLocked(client.getState()?.interaction ?? null);
}

export function useGestureLocked(): boolean {
  return isGestureLocked(useCoreSlice('interaction'));
}
