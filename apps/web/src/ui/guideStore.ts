import { useSyncExternalStore } from 'react';
import { pageStorage, readWork, resumeAllowed, type WorkStorage } from './fileLogic';
import { minutesBetween } from './guideLogic';

/** Kept in `localStorage` with the preferences, never in the project file and never sent anywhere. */
export const GUIDE_KEY = 'moulage.guide.v1';

interface Saved {
  open: boolean;
  chosen: boolean;
  firstStart: number | null;
  firstPdf: number | null;
}

export interface GuideState extends Saved {
  /** A work came back at startup: the first-start choices are never offered. */
  hadWork: boolean;
  /** The PDF was downloaded in this session. */
  downloaded: boolean;
  /** "Faccio da me": no examples hint either, for this session. */
  quiet: boolean;
  /** Minutes from the first start to the first PDF, only the session that got it. */
  minutes: number | null;
}

function read(storage: WorkStorage | null): Saved {
  const none: Saved = { open: false, chosen: false, firstStart: null, firstPdf: null };
  try {
    const raw = storage?.getItem(GUIDE_KEY);
    if (!raw) return none;
    const v = JSON.parse(raw) as Partial<Saved>;
    const num = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) ? x : null);
    return { open: v.open === true, chosen: v.chosen === true, firstStart: num(v.firstStart), firstPdf: num(v.firstPdf) };
  } catch {
    return none;
  }
}

export interface GuideStore {
  get(): GuideState;
  subscribe(l: () => void): () => void;
  /** "Una gonna, ti guido" and "Guidami". */
  open(): void;
  close(): void;
  /** "Parto da un esempio". */
  chooseExamples(): void;
  /** "Faccio da me". */
  chooseAlone(): void;
  /** The PDF is ready: the timer stops the first time. */
  pdfDownloaded(): void;
}

/** The store of the guide: `storage` and `now` are given so that tests do not touch the page. */
export function createGuideStore(storage: WorkStorage | null, hadWork: boolean, now: () => number = Date.now): GuideStore {
  const saved = read(storage);
  if (saved.firstStart === null) saved.firstStart = now();
  let state: GuideState = { ...saved, hadWork, downloaded: false, quiet: false, minutes: null };
  const listeners = new Set<() => void>();
  const persist = () => {
    const { open, chosen, firstStart, firstPdf } = state;
    try {
      storage?.setItem(GUIDE_KEY, JSON.stringify({ open, chosen, firstStart, firstPdf }));
    } catch {
      // storage full or denied: the guide goes on, only not remembered
    }
  };
  const set = (patch: Partial<GuideState>) => {
    state = { ...state, ...patch };
    persist();
    for (const l of listeners) l();
  };
  persist();
  return {
    get: () => state,
    subscribe(l) {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    open: () => set({ open: true, chosen: true, downloaded: false, minutes: null }),
    close: () => set({ open: false }),
    chooseExamples: () => set({ chosen: true }),
    chooseAlone: () => set({ chosen: true, quiet: true }),
    pdfDownloaded() {
      if (state.firstPdf === null && state.firstStart !== null) {
        const t = now();
        set({ downloaded: true, firstPdf: t, minutes: minutesBetween(state.firstStart, t) });
      } else set({ downloaded: true });
    },
  };
}

let singleton: GuideStore | null = null;
/** The store of the page, made at first use. */
export function guideStore(): GuideStore {
  const storage = pageStorage();
  const search = typeof window === 'undefined' ? '' : window.location.search;
  singleton ??= createGuideStore(storage, resumeAllowed(search) && readWork(storage) !== null);
  return singleton;
}

export function useGuideState(): GuideState {
  const s = guideStore();
  return useSyncExternalStore(s.subscribe, s.get, s.get);
}
