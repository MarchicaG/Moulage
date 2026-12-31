import type { CollarChip, CollarView, Command, CuffChip, CuffView, GestureId, PatternView, SelectionView } from '../generated';
import { CUFF_DEFAULT_MM, CUFF_HEIGHT_MAX_MM, FACING_DEFAULT_MM } from '../generated';
import { strings } from '../strings';
import { bandHeight, bandState } from './bandLogic';
import { elasticOn } from './elasticLogic';
import { facingState } from './facingLogic';
import { letterOf } from './patternLogic';

/**
 * The shirt collar and the cuff as the UI says them (M10, `docs/plans/M10-colletto.md`). Where one can go, whether it
 * holds and what is cut come from the core (`collarable`, `collars`, `cuffable`, `cuffs`, `extras`, and
 * `InteractionView.collar` for what a tap would do): here are only their words and the commands of a tap. While the
 * core names no such line there is nothing to show.
 */

/** How a neckline is finished: one of the three, always. */
export type NeckFinish = 'bias' | 'facing' | 'collar';

type Table = Pick<
  PatternView,
  'pieces' | 'bands' | 'bandEdges' | 'waist' | 'entry' | 'faceable' | 'facings' | 'facingEdges' | 'collarable' | 'collars' | 'collarEdges' | 'cuffable' | 'cuffs' | 'cuffEdges'
> &
  Partial<Pick<PatternView, 'elastics' | 'elasticEdges'>>;

/** What the choice of a neckline shows; `null` when the line selected is not one. */
export interface CollarState {
  /** The line of the collar: another one of the same neckline may be the one selected. */
  curve: number;
  chosen: NeckFinish;
  /** Those of the choice: the facing only where the core puts one. */
  options: readonly NeckFinish[];
  /** The core puts a collar here at a tap. */
  can: boolean;
  /** Why it does not, in words. */
  refused: string | null;
  /** With that, a zip down the front makes it go: the core puts it at a tap. */
  zip: boolean;
  help: string;
  tone: 'info' | 'warn';
  /** The sentence has to be read before the next tap: what the collar adds, or why it cannot go. */
  ahead: boolean;
  /** What the document has on this neckline, by line, also when it does not hold: what a tap takes away. */
  has: { band: number | null; facing: number | null; collar: number | null };
}

const lineOf = (selection: SelectionView | null): number | null => (selection?.type === 'edge' ? selection.curve : selection?.type === 'curve' ? selection.id : null);

/** The collar or the cuff of `list` on line `curve`, or on the border it is part of. */
function onBorder<T extends CollarView | CuffView>(pattern: Table, list: readonly T[], edges: PatternView['collarEdges'], curve: number): T | undefined {
  const along = (edges ?? []).find((e) => pattern.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.curve === curve);
  return list.find((v) => v.curve === curve) ?? (along === undefined ? undefined : list[along.band]);
}

/** `chip`: what the core says a tap on the collar would do, for the neckline selected. */
export function collarState(pattern: Table | null, selection: SelectionView | null, chip?: CollarChip): CollarState | null {
  const curve = lineOf(selection);
  if (pattern === null || curve === null) return null;
  const collar = onBorder(pattern, pattern.collars ?? [], pattern.collarEdges, curve);
  if (collar === undefined && !(pattern.collarable?.includes(curve) ?? false)) return null;
  const facing = facingState(pattern, selection);
  const band = bandState(pattern, selection);
  // Both in the document: the one that holds.
  const collared = collar !== undefined && (collar.problem === null || facing?.on !== true || facing.tone === 'warn');
  const chosen: NeckFinish = collared ? 'collar' : facing?.on === true ? 'facing' : 'bias';
  const told = chip?.curve === curve || (collar !== undefined && chip?.curve === collar.curve) ? chip : undefined;
  const problem = told === undefined ? (collar?.problem ?? null) : told.problem;
  const can = told !== undefined && told.problem === null;
  const zip = told?.problem === 'shutOut' && told.zipMm !== null;
  const state = {
    curve: collar?.curve ?? curve,
    chosen,
    options: facing === null ? (['bias', 'collar'] as const) : (['bias', 'facing', 'collar'] as const),
    can,
    refused: problem === null ? null : `${strings.collar.problem[problem]}${zip ? ` ${strings.collar.zipHelp}` : ''}`,
    zip,
    has: { band: band?.on === true ? band.curve : null, facing: facing?.entry ?? null, collar: collar?.curve ?? null },
  };
  if (collared) {
    if (collar.problem !== null) return { ...state, help: strings.collar.problem[collar.problem], tone: 'warn', ahead: false };
    return { ...state, help: collar.lapMm > 0 ? strings.collar.buttoned : strings.collar.flush, tone: 'info', ahead: false };
  }
  if (chosen === 'facing' && facing?.tone === 'warn') return { ...state, help: facing.help, tone: 'warn', ahead: false };
  if (chosen === 'bias' && state.refused !== null) return { ...state, help: state.refused, tone: 'info', ahead: true };
  const now = chosen === 'facing' ? (facing?.help ?? '') : strings.collar.biasOn;
  const adds = can && told.addsButtons;
  return { ...state, help: adds ? `${now} ${strings.collar.addsButtons}` : now, tone: 'info', ahead: adds };
}

/** The commands of a tap on `to`: what is there goes and the new one comes in one gesture, so in one step of Annulla. */
export function finishTap(state: CollarState, to: NeckFinish, gesture: GestureId): Command[] {
  if (to === state.chosen || (to === 'collar' && !state.can)) return [];
  // The core knows what the strip takes the place of, and names the step after it.
  if (to === 'bias') return [{ type: 'setBias', curve: state.curve, gesture }, { type: 'endGesture', gesture }];
  const { band, facing, collar } = state.has;
  const cmds: Command[] = [];
  if (band !== null) cmds.push({ type: 'edit', edit: { type: 'setBand', curve: band, mm: null }, gesture });
  // The step of Annulla is named after its first edit: what was chosen comes before what it takes the place of.
  if (to === 'facing' && facing === null) cmds.push({ type: 'edit', edit: { type: 'setFacing', curve: state.curve, mm: FACING_DEFAULT_MM }, gesture });
  if (to === 'collar') cmds.push({ type: 'setCollar', curve: state.curve, on: true, gesture });
  if (facing !== null && to !== 'facing') cmds.push({ type: 'edit', edit: { type: 'setFacing', curve: facing, mm: null }, gesture });
  if (collar !== null && to !== 'collar') cmds.push({ type: 'setCollar', curve: collar, on: false, gesture });
  return [...cmds, { type: 'endGesture', gesture }];
}

/** The commands of a tap on the zip that `refused` proposes: one step of Annulla. */
export const zipTap = (state: CollarState, gesture: GestureId): Command[] =>
  state.zip
    ? [
        { type: 'setFrontZip', curve: state.curve, gesture },
        { type: 'endGesture', gesture },
      ]
    : [];

/** What the switch "Polsino" shows; `null` when the line selected is not the end of a sleeve. */
export interface CuffState {
  /** The line of the cuff: another one of the same end may be the one selected. */
  curve: number;
  on: boolean;
  /** Of the cuff that is there, or the one a tap puts. */
  heightMm: number;
  /** The cuff holds: its height can be dragged. */
  holds: boolean;
  /** There is no room for one, or it would not hold: a tap would do nothing. */
  disabled: boolean;
  help: string;
  tone: 'info' | 'warn';
}

/** `chip` is how much room the core says there is up the sleeve. */
export function cuffState(pattern: Table | null, selection: SelectionView | null, chip?: CuffChip): CuffState | null {
  const curve = lineOf(selection);
  if (pattern === null || curve === null) return null;
  const most = chip === undefined ? CUFF_HEIGHT_MAX_MM : chip.mostMm;
  const cuff = onBorder(pattern, pattern.cuffs ?? [], pattern.cuffEdges, curve);
  if (cuff === undefined) {
    if (!(pattern.cuffable?.includes(curve) ?? false)) return null;
    const state = { curve, on: false, heightMm: CUFF_DEFAULT_MM, holds: false, tone: 'info' } as const;
    if (most === null) return { ...state, disabled: true, help: strings.cuff.noRoom };
    if (chip?.problem !== undefined) return { ...state, disabled: true, help: strings.cuff.problem[chip.problem] };
    const after = elasticOn(pattern, curve) === null ? strings.cuff.ends : strings.elastic.instead;
    return { ...state, disabled: false, help: `${strings.cuff.offer} ${after}` };
  }
  const state = { curve: cuff.curve, on: true, disabled: false, heightMm: cuff.heightMm };
  if (cuff.problem !== null) return { ...state, holds: false, help: strings.cuff.problem[cuff.problem], tone: 'warn' };
  const seam = cuff.opensSeam === null ? null : letterOf(cuff.opensSeam);
  const help = cuff.opensMm === null ? strings.cuff.closed : strings.cuff.opens(bandHeight(cuff.opensMm), seam, cuff.pair);
  const held = most !== null && most < CUFF_HEIGHT_MAX_MM && cuff.heightMm >= most;
  return { ...state, holds: true, help: `${help} ${strings.cuff.ends}${held ? ` ${strings.cuff.most}` : ''}`, tone: 'info' };
}
