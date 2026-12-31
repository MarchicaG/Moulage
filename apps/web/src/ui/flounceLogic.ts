import type { Command, DrapeView, GestureId, PatternView, FlounceChip, FlounceProblem, FlounceSpec, FlounceView, SelectionView } from '../generated';
import { FLOUNCE_FIRST_DEPTH_MM, FLOUNCE_FIRST_FULLNESS } from '../generated';
import type { FlounceAxes } from '../input/flounceGesture';
import { strings } from '../strings';
import { bandHeight } from './bandLogic';
import { because } from './elasticLogic';
import { letterOf } from './patternLogic';

/**
 * The flounce as the UI says and draws it (M8, `docs/plans/M8-volant.md`, T8; "flounce" in the code). Whether a line
 * can have one, its rings and how it falls come from the core (`PatternView.flounces`, `flounceEdges`, `extras`): here
 * are only its words, where its handles are drawn and the commands of a tap.
 */

/** The flounce a tap puts: the one the core answers for. */
export const FIRST_FLOUNCE: FlounceSpec = { depthMm: FLOUNCE_FIRST_DEPTH_MM, fullness: FLOUNCE_FIRST_FULLNESS };

/** What the switch shows; `null` when the line selected is not one for it. */
export interface FlounceState {
  /** The line of the flounce: another one of the same border may be the one selected. */
  curve: number;
  on: boolean;
  disabled: boolean;
  /** Its two values in words; `''` while it is not on the pattern. */
  size: string;
  help: string;
  tone: 'info' | 'warn';
  /** A flounce that does not hold on another line: a tap here takes it away too. */
  instead: number | null;
  /** The line selected is a seam, not a border. */
  seam: boolean;
}

export type Waves = 'few' | 'medium' | 'many';

/** The fullness in three words: the number says nothing to who has never cut one. */
export function wavesOf(fullness: number): Waves {
  return fullness < 1.85 ? 'few' : fullness < 2.45 ? 'medium' : 'many';
}

/** "8 cm", "8.5 cm": said as the height of a waistband. */
export const depthText = bandHeight;

export const wavesText = (fullness: number): string => strings.flounce.waves[wavesOf(fullness)];

type Table = Pick<PatternView, 'pieces' | 'flounces' | 'flounceEdges'> & Partial<Pick<PatternView, 'elastics' | 'elasticEdges'>>;

/** The flounce of the garment if it is on the pattern: what the handles change. */
export function heldFlounce(pattern: Pick<PatternView, 'flounces'> | null): FlounceView | null {
  return pattern?.flounces?.find((r) => r.problem === null) ?? null;
}

/** `chip`: what the core says of the line selected, while the garment has no flounce on the pattern. */
export function flounceState(pattern: Table | null, selection: SelectionView | null, chip: FlounceChip | undefined, place: 'table' | 'lines' = 'table'): FlounceState | null {
  if (pattern === null || selection === null) return null;
  const curve = selection.type === 'edge' || selection.type === 'centre' ? selection.curve : selection.type === 'curve' ? selection.id : null;
  if (curve === null) return null;
  const pieces = selection.type === 'edge' ? pattern.pieces.filter((p) => p.id === selection.piece) : pattern.pieces;
  const kinds = pieces.flatMap((p) => p.edges.filter((e) => e.curve === curve).map((e) => e.kind));
  const seam = !kinds.includes('free');
  const own = pattern.flounces?.[0];
  const why = (problem: FlounceProblem) => (problem === 'band' ? because(pattern, curve, strings.flounce.problem.band) : strings.flounce.problem[problem]);
  const along = (pattern.flounceEdges ?? []).some((e) => pattern.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.curve === curve);
  if (own !== undefined && (own.curve === curve || along)) {
    const state = { curve: own.curve, on: true, disabled: false, instead: null, seam };
    if (own.problem !== null) return { ...state, size: '', help: `${why(own.problem)} ${strings.flounce.without}`, tone: 'warn' };
    const size = `${depthText(own.depthMm)} · ${wavesText(own.fullness)}`;
    const tight = own.fullness < own.askedFullness - 0.05;
    return { ...state, size, help: tight ? strings.flounce.tight : place === 'lines' ? strings.flounce.onBody : strings.flounce.drag, tone: 'info' };
  }
  if (!kinds.some((k) => k === 'free' || k === 'seam' || k === 'centreSeam')) return null;
  const off = { curve, on: false, size: '', tone: 'info' as const, seam };
  if (own?.problem === null) return { ...off, disabled: true, instead: null, help: strings.flounce.elsewhere.replace('{l}', letterOf(own.label)) };
  if (chip?.curve !== curve) return null;
  const instead = own?.curve ?? null;
  return chip.problem === null ? { ...off, disabled: false, instead, help: strings.flounce.offer } : { ...off, disabled: true, instead, help: why(chip.problem) };
}

/** The commands of a tap on the switch: one gesture, so one step of Annulla. */
export function flounceTap(state: FlounceState, gesture: GestureId): Command[] {
  const set = (curve: number, flounce: FlounceSpec | null): Command => ({ type: 'setFlounce', curve, flounce, gesture });
  const cmds = state.on ? [set(state.curve, null)] : [...(state.instead === null ? [] : [set(state.instead, null)]), set(state.curve, FIRST_FLOUNCE)];
  return [...cmds, { type: 'endGesture', gesture }];
}

/** The two handles on the first ring: a point of the table on its outer edge, and the way each one goes. */
export interface FlounceGrip extends FlounceAxes {
  at: readonly [number, number];
}

/**
 * The outer edge of the ring is its depth away from the letter, against the arrow of the grain (which the core draws
 * from the outer edge in). The waves go to the right of the screen, whichever way the ring lies.
 */
export function flounceGrip(pattern: Pick<PatternView, 'extras' | 'flounces'> | null, geometry: Float32Array): FlounceGrip | null {
  const ring = pattern?.extras?.find((x) => x.kind === 'flounce' && x.part === 0);
  if (ring === undefined || heldFlounce(pattern) === null || ring.grain.count < 2) return null;
  const i = 2 * ring.grain.offset;
  const [ox, oy, ix, iy] = [geometry[i], geometry[i + 1], geometry[i + 2], geometry[i + 3]];
  if (ox === undefined || oy === undefined || ix === undefined || iy === undefined) return null;
  const len = Math.hypot(ox - ix, oy - iy);
  if (!(len > 0)) return null;
  const out: [number, number] = [(ox - ix) / len, (oy - iy) / len];
  const side: [number, number] = out[1] > 0 || (out[1] === 0 && out[0] < 0) ? [out[1], -out[0]] : [-out[1], out[0]];
  return {
    at: [ring.atMm[0] + ring.letterMm[0] + out[0] * ring.heightMm, ring.atMm[1] + ring.letterMm[1] + out[1] * ring.heightMm],
    out,
    side,
  };
}

/** From the handle of the depth to that of the waves, and from its middle to its end, px. */
export const WAVES_AWAY_PX = 50;
const WAVES_HALF_PX = 24;
/** The handle of the depth stands this far out of the edge, px. */
export const GRIP_OUT_PX = 20;

/**
 * How much room the table leaves on its right, px, for the handle of the waves to be in the panel
 * whole: the last ring is often the last thing on the table. Twice what is missing, because the
 * table is centred in what is left.
 */
export function gripRoom(grip: FlounceGrip | null, view: { scale: number; x: number }, widthPx: number): number {
  if (grip === null) return 0;
  const end = view.x + grip.at[0] * view.scale + grip.out[0] * GRIP_OUT_PX + grip.side[0] * WAVES_AWAY_PX + WAVES_HALF_PX;
  return Math.max(0, 2 * (end - widthPx));
}

/** Worn without its flounce: why, and that the pattern has it all the same; `null` when it is there. */
export function leftOutText(drape: Pick<DrapeView, 'flounceLeftOut'>): string | null {
  return drape.flounceLeftOut === undefined ? null : `${strings.flounce.leftOut[drape.flounceLeftOut]} ${strings.flounce.inPattern}`;
}

/** The step of the flounce in the order of sewing; `letters` as "F con F" are said by the caller's language. */
export function flounceStep(flounce: Pick<FlounceView, 'rings' | 'inSeam'> | undefined, letters: readonly string[]): string {
  return strings.ready.step.flounce(letters, flounce?.rings ?? 1, flounce?.inSeam ?? false);
}
