import type { ClosureChip, ClosureView, Mode, PatternView } from '../generated';
import { strings } from '../strings';
import { zipLength, type ZipState, type ZipStretch } from './zipLogic';

/**
 * The slit at the hem as the UI says and draws it (M8, "Tappa spacco"). As for the zip, where it goes, how
 * high it is and why it cannot come from the core (`InteractionView.slit`, `PatternView.slits`).
 */

/** What the switch "Spacco" shows; `null` where there is none: no seam selected, or one that does not rise from a hem. In Linee (`mode`) it has no handle to drag. */
export function slitState(slit: ClosureChip | null | undefined, mode?: Mode): ZipState | null {
  if (slit == null) return null;
  const { curve, on, problem } = slit;
  // One that is there stays in sight even if its seam left the hem: it has to be taken away.
  if (problem === 'notAtHem' && !on) return null;
  if (problem !== null) return { curve, on, length: '', disabled: !on, help: strings.slit.problem[problem], tone: 'warn' };
  const side = slit.place === 'left' || slit.place === 'right' ? `${strings.zip[slit.place]} ` : '';
  if (!on) return { curve, on, length: '', disabled: false, help: side + strings.slit.offer, tone: 'info' };
  const state = (help: string, tone: ZipState['tone']): ZipState => ({ curve, on, length: zipLength(slit), disabled: false, help, tone });
  if (slit.held !== null) return state(strings.slit.held, 'warn');
  if (slit.note === 'short') return state(strings.slit.short.replace('{n}', String(slit.askedCm ?? 0)), 'warn');
  return state(side + (mode === 'lines' ? strings.slit.onBody : strings.slit.drag), 'info');
}

export type SeamSwitch = 'zip' | 'slit';

const shown = (chip: ClosureChip | null | undefined): string => (chip?.on === true ? `${chip.labelCm}${chip.fly === true ? ' fly' : ''}` : '');

/** Which of the two the user has just changed on the seam selected; `null` on another seam, `last` if neither. */
export function lastChanged(
  before: { zip?: ClosureChip | null; slit?: ClosureChip | null },
  now: { zip?: ClosureChip | null; slit?: ClosureChip | null },
  last: SeamSwitch | null,
): SeamSwitch | null {
  if (before.zip?.curve !== now.zip?.curve) return null;
  if (shown(before.slit) !== shown(now.slit)) return 'slit';
  if (shown(before.zip) !== shown(now.zip)) return 'zip';
  return last;
}

/**
 * Of the two sentences the one to show: the switch that warns, else the one just changed, else the one that is on,
 * else the zip. A switch that is off and cannot be put does not talk over the other one just changed.
 */
export function helpOf(zip: ZipState, slit: ZipState, last: SeamSwitch | null): SeamSwitch {
  const warns = {
    zip: zip.tone === 'warn' && (zip.on || last !== 'slit'),
    slit: slit.tone === 'warn' && (slit.on || last !== 'zip'),
  };
  if (warns.zip !== warns.slit) return warns.slit ? 'slit' : 'zip';
  if (last !== null) return last;
  return slit.on && !zip.on ? 'slit' : 'zip';
}

/** That sentence, with the name of its switch when the words alone do not say which of the two they are about. */
export function oneHelp(zip: ZipState, slit: ZipState, last: SeamSwitch | null): { kind: SeamSwitch; state: ZipState } {
  const kind = helpOf(zip, slit, last);
  const state = kind === 'zip' ? zip : slit;
  if (state.tone === 'warn') return { kind, state };
  if (!zip.on && !slit.on) return { kind, state: { ...state, help: strings.slit.offerBoth } };
  return { kind, state: { ...state, help: `${strings[kind].name}: ${state.help.charAt(0).toLowerCase()}${state.help.slice(1)}` } };
}

/** The handle of a slit on the table: where the sewing starts, mm on its piece, and which way is into the piece and up the seam. */
export interface SlitGrip {
  piece: number;
  curve: number;
  at: readonly [number, number];
  inward: readonly [number, number];
  up: readonly [number, number];
}

type Slits = Pick<PatternView, 'slits' | 'slitEdges' | 'slitMarks'>;

/** The bars of the dashes of an open stretch and the gaps between them, mm. */
const BAR_MM = 14;
const GAP_MM = 9;

/** The stretches left open, by piece: bars instead of the whole line of a zip, because nothing closes them. */
export function slitStretches(pattern: Pick<Slits, 'slitEdges'> | null): Map<number, ZipStretch[]> {
  const out = new Map<number, ZipStretch[]>();
  for (const e of pattern?.slitEdges ?? []) {
    if (e.openMm === null) continue;
    const [from, to] = e.openMm;
    const dash = [`0 ${from.toFixed(1)}`];
    for (let at = from; at < to; at += BAR_MM + GAP_MM) dash.push(`${Math.min(BAR_MM, to - at).toFixed(1)} ${at + BAR_MM + GAP_MM < to ? GAP_MM : 100000}`);
    const list = out.get(e.piece) ?? [];
    list.push({ edge: e.edge, dash: dash.join(' ') });
    out.set(e.piece, list);
  }
  return out;
}

export function slitGrips(pattern: Slits | null): SlitGrip[] {
  const out: SlitGrip[] = [];
  for (const m of pattern?.slitMarks ?? []) {
    const slit = pattern?.slits?.[m.closure];
    if (!m.slider || slit === undefined) continue;
    const edge = pattern?.slitEdges?.find((e) => e.piece === m.piece && e.edge === m.edge && e.closure === m.closure);
    const rises = edge === undefined || edge.chainMm[1] >= edge.chainMm[0];
    const [x, y] = m.along;
    // The outline runs so that the inside is at (y, -x) of its direction, as for the handle of the hem.
    out.push({ piece: m.piece, curve: slit.curve, at: m.atMm, inward: [y, -x], up: rises ? [x, y] : [-x, -y] });
  }
  return out;
}

/** The step of the slit in the order of sewing: "Spacco di 20 cm al centro dietro: rifinisci…". */
export function slitStep(slit: Pick<ClosureView, 'labelCm' | 'place'> | undefined): string {
  if (slit === undefined || slit.labelCm === 0) return strings.slit.step;
  return strings.slit.stepLong.replace('{n}', String(slit.labelCm)).replace('{p}', strings.zip.place[slit.place]);
}
