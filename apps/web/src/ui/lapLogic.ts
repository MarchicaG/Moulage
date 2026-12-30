import type { ButtonsShut, PatternView } from '../generated';
import { CENTRE_FRONT } from '../generated';
import { strings } from '../strings';
import { edgeLabel, pathData, type PiecePath, type SeamLabel } from './patternLogic';

/**
 * The buttoned centre as the UI draws it (M8). The strip beyond the centre, the buttonholes and the buttons
 * come from the core (`PatternView.laps`): here are only their paths and the letter of the facing.
 */

/** The diameters offered, mm: that of a shirt, of a dress, of a jacket. */
export const BUTTON_SIZES = [10, 15, 22] as const;
export type ButtonSize = (typeof BUTTON_SIZES)[number];
/** The one a tap on "Bottoni" puts. */
export const FIRST_BUTTON_MM: ButtonSize = 15;

/** Why the buttons cannot go on the centre selected, and where a zip goes first; `null` where they can. */
export function buttonsShut(shut: ButtonsShut | undefined): string | null {
  if (shut === undefined) return null;
  const { first, instead, none } = strings.table.buttonsShut;
  if (shut.zip === null) return none;
  return shut.zip === shut.curve ? instead : first(strings.zip.place[shut.zip === CENTRE_FRONT ? 'centreFront' : 'centreBack']);
}

/** What is drawn of the laps of one piece, in its frame. */
export interface LapPath {
  edge: number;
  stripD: string;
  /** The buttonholes, `M a L b` each. */
  holesD: string;
  /** The middles of the buttons, and their radius, mm. */
  buttons: readonly (readonly [number, number])[];
  radiusMm: number;
}

/** By piece; a lap that does not hold is not drawn. */
export function lapPaths(pattern: Pick<PatternView, 'laps'> | null, geometry: Float32Array): Map<number, LapPath[]> {
  const out = new Map<number, LapPath[]>();
  const at = (i: number): [number, number] => [geometry[2 * i] ?? 0, geometry[2 * i + 1] ?? 0];
  for (const lap of pattern?.laps ?? []) {
    if (lap.problem !== null) continue;
    let holesD = '';
    for (let i = 0; i + 1 < lap.holes.count; i += 2) holesD += pathData(geometry, lap.holes.offset + i, 2);
    const list = out.get(lap.piece) ?? [];
    list.push({
      edge: lap.edge,
      stripD: pathData(geometry, lap.strip.offset, lap.strip.count, true),
      holesD,
      buttons: Array.from({ length: lap.buttons.count }, (_, i) => at(lap.buttons.offset + i)),
      radiusMm: lap.buttonMm / 2,
    });
    out.set(lap.piece, list);
  }
  return out;
}

/** The letter of the facing of each lap, beside the centre. */
export function lapLabels(pattern: Pick<PatternView, 'laps'> | null, paths: readonly PiecePath[], scale: number): SeamLabel[] {
  return (pattern?.laps ?? []).flatMap((lap) => {
    if (lap.problem !== null) return [];
    const label = edgeLabel(paths, lap, scale, { key: `lap-${lap.piece}-${lap.edge}`, label: lap.label, dart: false, diffMm: null, sewnMm: undefined });
    return label === null ? [] : [label];
  });
}
