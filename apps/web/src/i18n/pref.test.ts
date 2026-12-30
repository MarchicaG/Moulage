import { afterEach, describe, expect, it, vi } from 'vitest';
import { LANGUAGE_KEY, storeLanguage, storedLanguage } from './pref';

function page(address: string, kept: string | null, denied = false) {
  const store = new Map<string, string>(kept === null ? [] : [[LANGUAGE_KEY, kept]]);
  const location = { href: address, search: new URL(address).search };
  const replaceState = vi.fn((_state: unknown, _title: string, url: URL) => {
    location.href = url.href;
    location.search = url.search;
  });
  vi.stubGlobal('window', {
    location,
    history: { state: null, replaceState },
    get localStorage() {
      if (denied) throw new Error('denied');
      return { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    },
  });
  return { store, location, replaceState };
}

describe('the language kept', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('is the one chosen, and `?lang=` wins for a visit without being kept', () => {
    page('http://x/', 'en');
    expect(storedLanguage()).toBe('en');
    const { store } = page('http://x/?lang=it', 'en');
    expect(storedLanguage()).toBe('it');
    expect(store.get(LANGUAGE_KEY)).toBe('en');
  });

  it('a choice made by hand wins over the address at the next reload', () => {
    const { store, location } = page('http://x/?example=gonna&lang=en', null);
    storeLanguage('it');
    expect(store.get(LANGUAGE_KEY)).toBe('it');
    expect(location.search).toBe('?example=gonna');
    expect(storedLanguage()).toBe('it');
  });

  it('without a storage nothing breaks, and an unknown language is no choice', () => {
    const { replaceState } = page('http://x/', null, true);
    storeLanguage('en');
    expect(replaceState).not.toHaveBeenCalled();
    expect(storedLanguage()).toBe('en');
    page('http://x/?lang=fr', 'de');
    expect(storedLanguage()).toBe('en');
  });

  it('is English at the first run', () => {
    page('http://x/', null);
    expect(storedLanguage()).toBe('en');
  });
});
