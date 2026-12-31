import type { Command, Edit, FacingView, GestureId, PatternView, SelectionView } from '../generated';
import { FACING_DEFAULT_MM } from '../generated';
import { fmt } from '../i18n';
import { strings } from '../strings';
import { bandState } from './bandLogic';
import { elasticOff, elasticOn } from './elasticLogic';

/**
 * The facing of a border as the UI says it (M8). The core decides which lines can have one (`faceable`), whether
 * it holds and what is cut (`facings`, `extras`): here are only its words and the edits of a tap. A facing and a
 * waistband on the same border are one choice: putting one takes the other away, in one step of Annulla.
 */

/** What the switch "Paramontura" shows; `null` when the line selected is not one for it. */
export interface FacingState {
  /** The line of the facing: another one of the same border may be the one selected. */
  curve: number;
  on: boolean;
  /** The line of the facing the document has on this border, also when it does not hold. */
  entry: number | null;
  help: string;
  tone: 'info' | 'warn';
}

type Table = Pick<PatternView, 'pieces' | 'bands' | 'bandEdges' | 'waist' | 'entry' | 'faceable' | 'facings' | 'facingEdges'> & Partial<Pick<PatternView, 'elastics' | 'elasticEdges'>>;

const cm = (mm: number): string => fmt.num(Math.round(mm) / 10);

function onHelp(f: FacingView): Pick<FacingState, 'help' | 'tone'> {
  if (f.problem !== null) return { help: strings.facing.problem[f.problem], tone: 'warn' };
  // To the millimetre, as it is said: 59.97 mm is not "only 6 cm".
  const width = Math.round(f.widthMm) < FACING_DEFAULT_MM ? strings.facing.narrower : strings.facing.wide;
  const turned = f.turned ? ` ${strings.facing.turned}` : '';
  return { help: `${width.replace('{n}', cm(f.widthMm))}${turned} ${strings.facing.inside}`, tone: 'info' };
}

export function facingState(pattern: Table | null, selection: SelectionView | null): FacingState | null {
  if (pattern === null) return null;
  const curve = selection?.type === 'edge' ? selection.curve : selection?.type === 'curve' ? selection.id : null;
  if (curve === null) return null;
  const facings = pattern.facings ?? [];
  const along = (pattern.facingEdges ?? []).find((e) => pattern.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.curve === curve);
  const facing = facings.find((f) => f.curve === curve) ?? (along === undefined ? undefined : facings[along.band]);
  // Where both are in the document the waistband wins: the switch shows off and a tap changes them over.
  if (facing !== undefined && facing.problem !== 'band') return { curve: facing.curve, on: true, entry: facing.curve, ...onHelp(facing) };
  if (facing === undefined && !(pattern.faceable?.includes(curve) ?? false)) return null;
  const banded = facing !== undefined || bandState(pattern, selection)?.on === true;
  const offer = elasticOn(pattern, curve) !== null ? strings.elastic.instead : banded ? strings.facing.insteadOfBand : strings.facing.offer;
  return { curve: facing?.curve ?? curve, on: false, entry: facing?.curve ?? null, help: `${offer} ${strings.facing.inside}`, tone: 'info' };
}

/** A tap on "Paramontura": `band` is the line of the waistband on the same border, if there is one. */
export function facingTap(state: FacingState, band: number | null): Edit[] {
  if (state.on) return [{ type: 'setFacing', curve: state.curve, mm: null }];
  const off: Edit[] = band === null ? [] : [{ type: 'setBand', curve: band, mm: null }];
  return [...off, { type: 'setFacing', curve: state.curve, mm: FACING_DEFAULT_MM }];
}

/** A tap on "Cinturino": `facing` is the line of the facing on the same border, if there is one. */
export function bandTap(band: { curve: number; on: boolean; heightMm: number }, facing: number | null): Edit[] {
  if (band.on) return [{ type: 'setBand', curve: band.curve, mm: null }];
  const off: Edit[] = facing === null ? [] : [{ type: 'setFacing', curve: facing, mm: null }];
  return [...off, { type: 'setBand', curve: band.curve, mm: band.heightMm }];
}

/** The edits of one tap: one gesture, so one step of Annulla. `elastic`: the line of the one they take the place of. */
export function inOneStep(newGesture: () => GestureId, emit: (cmd: Command) => void, edits: readonly Edit[], elastic: number | null = null): void {
  const gesture = newGesture();
  if (elastic !== null) emit(elasticOff(elastic, gesture));
  for (const edit of edits) emit({ type: 'edit', edit, gesture });
  emit({ type: 'endGesture', gesture });
}
