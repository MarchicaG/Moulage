import type { GuideView, Mode, PatternView } from '../generated';
import type { GuideCondition, GuideStep } from './guideRecipes';

/** What the recipe is compared with: the facts of the core, the mode, and the download of the PDF. */
export interface GuideFacts {
  view: GuideView;
  /** The zips, the waistbands and the facings of the table; `null` before the first one. */
  pattern: Pick<PatternView, 'closures' | 'bands' | 'facings'> | null;
  mode: Mode;
  downloaded: boolean;
}

/**
 * Whether a condition holds. Two limits of the facts (notes of T01): `closedZones` is 0 in Linee
 * without pieces, and `printable` is false unless the table is looked at: the recipe uses neither
 * of them as a step, only `pieces`, which holds in every mode.
 */
export function holds(c: GuideCondition, f: GuideFacts): boolean {
  switch (c.kind) {
    case 'traced':
      return f.view.traced.includes(c.line);
    case 'pieces':
      return f.view.pieces >= c.atLeast;
    case 'hemDropped':
      return f.view.hemDropped;
    case 'centreSeams':
      return f.view.centreSeams >= c.atLeast;
    case 'zip':
      return f.pattern?.closures?.some((x) => x.kind === 'zip' && x.problem === null) === true;
    case 'waistFinished':
      return f.pattern?.bands?.some((b) => b.problem === null) === true || f.pattern?.facings?.some((x) => x.problem === null) === true;
    case 'leftBody':
      // Back in Corpo with work already done (to change size, to try the garment on) is not the start again.
      // The centres are not asked: with the mirror on they always count as traced.
      return f.mode !== 'body' || f.view.pieces > 0 || f.view.traced.some((k) => k === 'waist' || k === 'hips' || k === 'sideL');
    case 'downloaded':
      return f.downloaded;
  }
}

export interface CurrentStep {
  /** 0-based position in the recipe; `total` when everything is done. */
  index: number;
  total: number;
  step: GuideStep | null;
  finished: boolean;
  /** The step is done in another mode than the current one: the strip asks to tap `step.mode`. */
  needsMode: Mode | null;
}

/**
 * The step to show: the first one the facts do not say done. It is derived, never counted: an
 * undo that removes a fact brings the step back, a user who did more than asked skips ahead,
 * a reload gives the same answer.
 */
export function currentStep(recipe: readonly GuideStep[], f: GuideFacts): CurrentStep {
  const index = recipe.findIndex((s) => !holds(s.done, f));
  const step = recipe[index];
  if (step === undefined) return { index: recipe.length, total: recipe.length, step: null, finished: true, needsMode: null };
  return { index, total: recipe.length, step, finished: false, needsMode: step.mode === f.mode ? null : step.mode };
}

/** The reference to light for the current step: only when the user is in the right mode. */
export function highlightFor(c: CurrentStep): GuideStep['highlight'] {
  return c.step !== null && c.needsMode === null ? c.step.highlight : null;
}

/** Who sees the three first-start choices: an empty document, nothing chosen yet, no work resumed. */
export function showPills(p: { empty: boolean; chosen: boolean; hadWork: boolean; mode: Mode }): boolean {
  return p.empty && !p.chosen && !p.hadWork && p.mode !== 'pattern';
}

/** "Hai fatto la tua prima gonna in 12 minuti"; at least one minute. */
export function minutesBetween(startMs: number, endMs: number): number {
  return Math.max(1, Math.round((endMs - startMs) / 60_000));
}

/** The mode button to light: the mode the step needs, or the one that ends it. */
export function modeToLight(c: CurrentStep): Mode | null {
  return c.needsMode ?? c.step?.lightMode ?? null;
}

/** The commands that put another garment in place of the one the guide is about  (a file, an example). */
export function replacesDocument(command: string): boolean {
  return command === 'loadDocument' || command === 'openExample';
}

/**
 * A sketch replaces the garment when it becomes `shown`, not when `drawSketch` is sent: a refused or
 * withdrawn sketch changes nothing (review M6-a-2 m14).
 */
export function sketchReplacesGuide(prevShown: boolean, shown: boolean): boolean {
  return shown && !prevShown;
}
