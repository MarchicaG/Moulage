import type { Lang } from '../generated';

/** Where the choice of the language is kept: an app preference, not in the file of the garment (M9). */
export const LANGUAGE_KEY = 'moulage.lang.v1';

/** The language of an app nobody chose one in, whatever the browser says (M9). */
const DEFAULT_LANGUAGE: Lang = 'en';

/** The languages of the switch, each by its own name: a reader finds it whatever the interface says. */
export const LANGUAGES: readonly { lang: Lang; name: string }[] = [
  { lang: 'en', name: 'English' },
  { lang: 'it', name: 'Italiano' },
];

const asLanguage = (text: string | null): Lang | null => (text === 'en' || text === 'it' ? text : null);

/** The language to start in: `?lang=` for this visit, then the one chosen, then the default. */
export function storedLanguage(): Lang {
  if (typeof window === 'undefined') return DEFAULT_LANGUAGE;
  const asked = asLanguage(new URLSearchParams(window.location.search).get('lang'));
  if (asked !== null) return asked;
  try {
    return asLanguage(window.localStorage.getItem(LANGUAGE_KEY)) ?? DEFAULT_LANGUAGE;
  } catch {
    // No storage (private window): the default.
    return DEFAULT_LANGUAGE;
  }
}

/** Keeps the language chosen with the switch, and drops `?lang=` from the address: a reload must not undo the choice. */
export function storeLanguage(lang: Lang): void {
  try {
    window.localStorage.setItem(LANGUAGE_KEY, lang);
  } catch {
    // No storage: the choice holds until the page is closed.
  }
  const url = new URL(window.location.href);
  if (!url.searchParams.has('lang')) return;
  url.searchParams.delete('lang');
  window.history.replaceState(window.history.state, '', url);
}
