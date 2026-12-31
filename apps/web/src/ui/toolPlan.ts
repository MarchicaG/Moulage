import type { InteractionView, PatternView } from '../generated';
import { bandState } from './bandLogic';
import { collarState, cuffState } from './collarLogic';
import { elasticState } from './elasticLogic';
import { facingState } from './facingLogic';
import { flounceState } from './flounceLogic';
import { centreLoss, neckLoss, seamLoss, withLoss, withOffLoss } from './lossLogic';
import { centreChoice } from './patternLogic';
import { pocketState } from './pocketLogic';
import { slitState } from './slitLogic';
import { zipState } from './zipLogic';

/**
 * What a line or an edge selected shows of all it can have: first what makes sense there, the rest behind one
 * "More", and one sentence. The states are those of the rows; here is only which of them are in sight.
 */

/** In the order they are shown. The ways to finish a waist or the end of a sleeve come together: `band` or `cuff`, then `elastic`. */
export const TOOL_ORDER = ['centre', 'zip', 'slit', 'pocket', 'band', 'cuff', 'elastic', 'facing', 'collar', 'flounce'] as const;
export type ToolKind = (typeof TOOL_ORDER)[number];

export interface Tool {
  kind: ToolKind;
  /** It is on the garment, or it is a choice that always has an answer. */
  on: boolean;
  /** It cannot go here. */
  off: boolean;
  /** Its sentence has to be read before the next tap: what the tap takes away, or what does not hold. */
  warn: boolean;
  /** With its slider it wants the row for itself. */
  wide?: boolean;
}

/** So many are in sight when an edge is selected, more only if more are on. */
const FIRST = 2;

/** What is in sight as an edge is selected: what it has, then what it can have. */
export function firstTools(tools: readonly Tool[]): ToolKind[] {
  const first = tools.filter((t) => t.on);
  if (!first.some((t) => t.wide)) for (const t of tools) if (first.length < FIRST && !t.on && !t.off) first.push(t);
  return first.map((t) => t.kind);
}

export interface ToolPlan {
  shown: ToolKind[];
  /** How many are behind "More". */
  folded: number;
  /** Whose sentence is said: one, and with it every warning about what is in sight. */
  says: ToolKind[];
}

/**
 * `kept` are those in sight since the edge was selected: none goes away under the finger. `asked` is the one
 * pointed at or tapped last.
 */
export function planTools(tools: readonly Tool[], kept: readonly ToolKind[], open: boolean, asked: ToolKind | null): ToolPlan {
  const inSight = tools.filter((t) => open || t.on || kept.includes(t.kind));
  const warns = inSight.filter((t) => t.warn && !t.off);
  const one = inSight.find((t) => t.kind === asked) ?? (warns.length > 0 ? undefined : (inSight.find((t) => t.on && t.kind !== 'centre') ?? inSight[0]));
  const says = new Set([...(one === undefined ? [] : [one.kind]), ...warns.map((t) => t.kind)]);
  return { shown: inSight.map((t) => t.kind), folded: tools.length - inSight.length, says: TOOL_ORDER.filter((k) => says.has(k)) };
}

type Now = Pick<InteractionView, 'mode' | 'selection' | 'closure' | 'slit' | 'pocket' | 'flounce' | 'collar' | 'cuff' | 'elastic' | 'losses' | 'buttonsShut'>;

/** The tools of what is selected, as their rows have them. `centre`: the choice of the centre is here too. */
export function toolsOf(pattern: PatternView | null, now: Now | null, place: 'table' | 'lines', centre: boolean): Tool[] {
  if (now === null || now.selection === null) return [];
  const { selection, losses } = now;
  const found = new Map<ToolKind, Omit<Tool, 'kind'>>();
  const put = (kind: ToolKind, state: { on: boolean; disabled?: boolean; tone: 'info' | 'warn' } | null, wide = false) => {
    if (state !== null) found.set(kind, { on: state.on, off: state.disabled === true, warn: state.tone === 'warn', wide });
  };
  const choice = centre ? centreChoice(pattern, selection) : null;
  if (choice !== null) put('centre', { on: true, tone: choice.problem != null || now.buttonsShut !== undefined || centreLoss(losses) !== null ? 'warn' : 'info' });
  const zip = zipState(now.closure, pattern);
  const slit = zip === null ? null : slitState(now.slit, now.mode);
  const lossy = <S extends { tone: 'info' | 'warn' }>(state: S | null, gone: boolean): S | null => (state !== null && gone ? { ...state, tone: 'warn' } : state);
  if (zip !== null) put('zip', lossy(zip, seamLoss(zip, null, losses) !== null));
  if (zip !== null && slit !== null) put('slit', lossy(slit, seamLoss(null, slit, losses) !== null));
  const pocket = pocketState(now.pocket, pattern);
  put('pocket', pocket && withLoss(pocket, losses?.pocket));
  const band = bandState(pattern, selection);
  put('band', band && withLoss(band, losses?.band, 'facing', 'elastic'), band?.on === true && band.holds);
  const collar = collarState(pattern, selection, now.collar);
  if (collar !== null) put('collar', { on: true, tone: neckLoss(collar, losses).tone });
  const facing = collar === null ? facingState(pattern, selection) : null;
  put('facing', facing && withLoss(facing, losses?.facing, 'band', 'elastic'));
  const cuff = cuffState(pattern, selection, now.cuff);
  put('cuff', cuff && withOffLoss(withLoss(cuff, losses?.cuff, 'elastic'), losses?.cuff), cuff?.on === true && cuff.holds);
  const elastic = elasticState(pattern, selection, now.elastic);
  put('elastic', elastic && withOffLoss(withLoss(elastic, losses?.elastic), losses?.elastic), elastic?.on === true && elastic.holds);
  put('flounce', flounceState(pattern, selection, now.flounce, place));
  return TOOL_ORDER.flatMap((kind) => {
    const tool = found.get(kind);
    return tool === undefined ? [] : [{ kind, ...tool }];
  });
}
