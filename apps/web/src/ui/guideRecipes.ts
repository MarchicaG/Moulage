import type { Mode, RefLineKey } from '../generated';
import type { Strings } from '../i18n';

/**
 * What says a step is done (D105): a comparison with the facts the core publishes
 * (`GuideView`, and the zip and the waistband of `PatternView`) or with two things only the page knows. Data, not code: the UI decides nothing.
 */
export type GuideCondition =
  | { kind: 'traced'; line: RefLineKey }
  | { kind: 'pieces'; atLeast: number }
  | { kind: 'hemDropped' }
  | { kind: 'centreSeams'; atLeast: number }
  /** A zip on the pattern, wherever it is. */
  | { kind: 'zip' }
  /** The waist finished: a waistband, or a facing for who prefers one. */
  | { kind: 'waistFinished' }
  /** The user has left the Corpo mode (the size is chosen there; no fact says it). */
  | { kind: 'leftBody' }
  /** The PDF was downloaded in this session (the page hears `exportReady`). */
  | { kind: 'downloaded' };

export interface GuideStep {
  /** The sentence of the step, in `strings.recipes.skirt`. */
  text: keyof Strings['recipes']['skirt'];
  /** The mode where the step is done; elsewhere the strip asks to tap that mode. */
  mode: Mode;
  /** The reference lit on the body while the step is current (and the mode is right). */
  highlight: RefLineKey | null;
  done: GuideCondition;
  /** A mode button to light while the step is current in its own mode (the step ends by leaving it). */
  lightMode?: Mode;
}

/**
 * The first garment, a skirt (`GUIDED_STEPS` of `make_golden.rs`, notes of T03): waist, hips and
 * side traced, the front and the back as pieces, the hem lowered, the centre back sewn with its zip, the waistband,
 * the PDF: a skirt that is finished. The three lines can be done in any order, so can what is done on the pattern. The
 * zip comes right after the seam, whose edge is still selected: it is one tap.
 */
export const SKIRT_RECIPE: readonly GuideStep[] = [
  { text: 'size', mode: 'body', highlight: null, done: { kind: 'leftBody' }, lightMode: 'lines' },
  { text: 'waist', mode: 'lines', highlight: 'waist', done: { kind: 'traced', line: 'waist' } },
  { text: 'hips', mode: 'lines', highlight: 'hips', done: { kind: 'traced', line: 'hips' } },
  { text: 'side', mode: 'lines', highlight: 'sideL', done: { kind: 'traced', line: 'sideL' } },
  { text: 'front', mode: 'pieces', highlight: null, done: { kind: 'pieces', atLeast: 1 } },
  { text: 'back', mode: 'pieces', highlight: null, done: { kind: 'pieces', atLeast: 2 } },
  // Nothing lit on the body: pulled there, the line of the hem bends into a spike instead of going down.
  { text: 'hem', mode: 'pattern', highlight: null, done: { kind: 'hemDropped' } },
  { text: 'centre', mode: 'pattern', highlight: null, done: { kind: 'centreSeams', atLeast: 1 } },
  { text: 'zip', mode: 'pattern', highlight: null, done: { kind: 'zip' } },
  { text: 'waistband', mode: 'pattern', highlight: null, done: { kind: 'waistFinished' } },
  { text: 'print', mode: 'pattern', highlight: null, done: { kind: 'downloaded' } },
];
