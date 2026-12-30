import { createContext, useContext, useSyncExternalStore, type ReactNode } from 'react';
import type { Command } from '../generated';
import type { CoreClient, UiState } from './client';

const Ctx = createContext<CoreClient | null>(null);

export function CoreProvider({ client, children }: { client: CoreClient; children: ReactNode }) {
  return <Ctx.Provider value={client}>{children}</Ctx.Provider>;
}

export function useClient(): CoreClient {
  const c = useContext(Ctx);
  if (!c) throw new Error('CoreProvider missing');
  return c;
}

/** Reads one section; re-renders only when that section's identity changes. */
export function useCoreSlice<K extends keyof UiState>(key: K): UiState[K] | null {
  const c = useClient();
  const read = () => c.getState()?.[key] ?? null;
  return useSyncExternalStore(c.subscribe, read, read); // the same read for server rendering (tests)
}

export function useDispatch(): (cmd: Command) => void {
  const c = useClient();
  return (cmd) => c.dispatch(cmd);
}
