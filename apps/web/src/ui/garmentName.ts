import { useSyncExternalStore } from 'react';
import { displayName, pageStorage, type WorkStorage } from './fileLogic';

/** Next to the saved work in `localStorage`: the name is not part of the document of the core. */
export const NAME_KEY = 'moulage.name.v1';

export const NAME_MAX = 40;

/** Control characters out, nothing else touched. */
export function cleanName(text: string): string {
  return text.replace(/[\u0000-\u001f]/g, '');
}

/** "gonna-estiva.mou.json" gives "gonna estiva". */
export function nameFromFile(file: string): string {
  return displayName(file).replace(/[-_]+/g, ' ').trim().slice(0, NAME_MAX);
}

let name = '';
const listeners = new Set<() => void>();

/** The name of the garment, shared by the print bar and the file menu. */
export const garmentName = {
  get: () => name,
  subscribe(l: () => void): () => void {
    listeners.add(l);
    return () => listeners.delete(l);
  },
  /** Sets the name and keeps it beside the work. */
  set(next: string, storage: WorkStorage | null = pageStorage()): void {
    const clean = cleanName(next);
    if (clean === name) return;
    name = clean;
    try {
      storage?.setItem(NAME_KEY, clean);
    } catch {
      // storage full or denied: the name lives on in the page
    }
    for (const l of listeners) l();
  },
  /** The name kept last time (startup resume). */
  restore(storage: WorkStorage | null = pageStorage()): void {
    let text: string | null = null;
    try {
      text = storage?.getItem(NAME_KEY) ?? null;
    } catch {
      text = null;
    }
    if (text === null || text === name) return;
    name = cleanName(text).slice(0, NAME_MAX);
    for (const l of listeners) l();
  },
  /** An opened file proposes its name only when there is none. */
  proposeFrom(file: string, storage: WorkStorage | null = pageStorage()): void {
    if (name.trim() === '') garmentName.set(nameFromFile(file), storage);
  },
};

export function useGarmentName(): string {
  return useSyncExternalStore(garmentName.subscribe, garmentName.get);
}
