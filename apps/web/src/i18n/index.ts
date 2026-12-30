/**
 * All user-facing text (M9). The core only sends keys (D8), except for names and prints.
 *
 * A folder per language, a file per area. `it` gives the shape: a key that is missing in `en`, one
 * too many or a function with other arguments does not compile.
 */
import type { EditLabel, Lang } from '../generated';
import { storedLanguage } from './pref';
import * as enAreas from './en';
import * as itAreas from './it';

/** The areas of `strings.ts` are flat, those added after it have their own name. */
const compose = ({ app, body, closures, lines, pieces, pattern, examples, pills, errors, ...named }: typeof itAreas) => ({
  ...app,
  ...body,
  ...closures,
  ...lines,
  ...pieces,
  ...pattern,
  ...examples,
  ...pills,
  ...errors,
  ...named,
});

const it = compose(itAreas);
export type Strings = typeof it;
const en: Strings = compose(enAreas);
export const catalog: Record<Lang, Strings> = { en, it };

/** The language of `strings`. */
export let language: Lang = storedLanguage();
/**
 * The text in the current language: a live binding, to read when it is needed. A module that keeps
 * a piece of it in a constant stays in the old language after a switch.
 */
export let strings: Strings = catalog[language];

const listeners = new Set<(lang: Lang) => void>();

/** Calls `listener` after every change of language (`main.tsx`: the core; `App`: the interface). */
export function onLanguage(listener: (lang: Lang) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Changes the language of the interface, of the document of the page and, by the listeners, of the core. */
export function setLanguage(lang: Lang): void {
  language = lang;
  strings = catalog[lang];
  if (typeof document !== 'undefined') document.documentElement.lang = lang;
  for (const listener of listeners) listener(lang);
}

/** The numbers of the current language: a point in English, a comma in Italian. */
export const fmt = {
  /** `x` with `digits` decimals; without, as many as it has. */
  num(x: number, digits?: number): string {
    const text = digits === undefined ? String(x) : x.toFixed(digits);
    return language === 'it' ? text.replace('.', ',') : text;
  },
  /** Millimetres as centimetres, to the millimetre: "4.5 cm", "4 cm". */
  cm(mm: number): string {
    return `${fmt.num(Math.round(mm) / 10)} cm`;
  },
  /** The number typed, with a point or a comma in any language; `null` if it is not one. */
  parse(text: string): number | null {
    const plain = text.trim().replace(',', '.');
    if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(plain)) return null;
    return Number(plain);
  },
};

/** The text of an undo or redo step, for the tooltip of the button. */
export function describeEdit(label: EditLabel): string {
  switch (label.type) {
    case 'setMeasurement':
      return strings.measurement[label.key];
    case 'applySize':
      return `${strings.editLabel.applySize} ${label.size}`;
    default:
      return strings.editLabel[label.type];
  }
}

export { storedLanguage };
