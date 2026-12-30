import { useEffect } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { useGestureLocked } from './gestureLock';

/** After the last change, wait this long (and no open gesture) before asking: one request per finished gesture. */
const ASK_AFTER_MS = 250;
const ALL_SIZES = 9;

/**
 * Asks the core for the check of the garment at every size while `active` (the Corpo panel or the open
 * print bar is on screen). A change of the document empties the result, which asks again; a result
 * that is complete or already running is never asked twice.
 */
export function useSizeCheck(active: boolean): void {
  const client = useClient();
  const locked = useGestureLocked();
  const sizes = useCoreSlice('sizes');
  const total = useCoreSlice('avatar')?.sizes.length || ALL_SIZES;
  const done = (sizes?.checks.length ?? 0) >= total;
  const running = sizes?.running ?? false;
  useEffect(() => {
    if (!active || locked || done || running) return;
    const t = setTimeout(() => client.dispatch({ type: 'checkSizes' }), ASK_AFTER_MS);
    return () => clearTimeout(t);
  }, [client, active, locked, done, running, sizes?.checks.length]);
}
