import { CENTRE_FRONT } from '../generated';
import type { ClosureChip, ClosureView, Mode, PatternView, SelectionView } from '../generated';
import { strings } from '../strings';
import { flyState, type FlyState } from './flyLogic';

/**
 * The zip as the UI says and draws it (M8-T13). The core decides where a zip goes, how long it is
 * and why it cannot (`InteractionView.closure`, `PatternView.closures`): here are only its words and
 * what to put on the paths the table already has.
 */

/** What the switch "Cerniera" shows; `null` when no seam is selected. */
export interface ZipState {
  curve: number;
  on: boolean;
  /** "22 cm" of the zip that is there; `''` without one. */
  length: string;
  /** A seam that takes no zip: the switch is there, off, and `help` says why. */
  disabled: boolean;
  /** One sentence under the switch: the reason, the note or what to do. */
  help: string;
  tone: 'info' | 'warn';
  /** The switch "Coperta dalla patta" beside it; absent where none is offered. */
  fly?: FlyState;
}

export function zipLength(closure: Pick<ClosureChip, 'labelCm'>): string {
  return strings.zip.length.replace('{n}', String(closure.labelCm));
}

/** With `pattern` it also says why a fly does not hold. */
export function zipState(closure: ClosureChip | null | undefined, pattern: Pick<PatternView, 'flies' | 'closures'> | null = null): ZipState | null {
  if (closure == null) return null;
  const zip = plainState(closure);
  const fly = flyState(closure, pattern);
  if (fly === null) return zip;
  // One sentence for the two switches: what stops the zip, else what the fly says.
  return zip.tone === 'warn' || fly.help === null ? { ...zip, fly } : { ...zip, help: fly.help, tone: fly.tone, fly };
}

function plainState(closure: ClosureChip): ZipState {
  const { curve, on, problem } = closure;
  if (problem !== null) {
    const opens = strings.zip.place[closure.opens === CENTRE_FRONT ? 'centreFront' : 'centreBack'];
    return { curve, on, length: '', disabled: !on, help: strings.zip.problem[problem].replace('{p}', opens), tone: 'warn' };
  }
  // Of a seam that is there twice, the side that opens.
  const side = closure.place === 'left' || closure.place === 'right' ? strings.zip[closure.place] : null;
  if (!on) return { curve, on, length: '', disabled: false, help: closure.fly === true ? strings.fly.offer : (side ?? strings.zip.offer), tone: 'info' };
  const length = zipLength(closure);
  const state = (help: string, tone: ZipState['tone']): ZipState => ({ curve, on, length, disabled: false, help, tone });
  if (closure.held !== null) return state(strings.zip.held, 'warn');
  if (closure.note === 'short') return state(strings.zip.short.replace('{n}', String(closure.askedCm ?? 0)), 'warn');
  if (closure.note === 'moved') return state(strings.zip.moved, 'info');
  return state(closure.whole ? strings.zip.whole : side !== null ? `${side} ${strings.zip.drag}` : strings.zip.drag, 'info');
}

/** The centre selected in Linee, by name; `null` for anything else. */
export function centreName(selection: SelectionView | null, mode: Mode | undefined): string | null {
  if (mode !== 'lines' || selection?.type !== 'centre') return null;
  return selection.curve === CENTRE_FRONT ? strings.snap.refLine.centerFront : strings.snap.refLine.centerBack;
}

/** A stretch of an edge that a zip opens: `dash` draws only that part of the path of the edge, in millimetres. */
export interface ZipStretch {
  edge: number;
  dash: string;
}

/** A slider on the table: where it is on its piece, mm, and its way along the seam. */
export interface ZipSlider {
  piece: number;
  curve: number;
  at: readonly [number, number];
  along: readonly [number, number];
}

type Zips = Pick<PatternView, 'closureEdges' | 'closureMarks' | 'closures'>;

/** The stretches to draw, by piece. */
export function zipStretches(pattern: Pick<Zips, 'closureEdges'> | null): Map<number, ZipStretch[]> {
  const out = new Map<number, ZipStretch[]>();
  for (const e of pattern?.closureEdges ?? []) {
    if (e.openMm === null) continue;
    const [from, to] = e.openMm;
    const list = out.get(e.piece) ?? [];
    // Nothing up to `from`, then the stretch, then nothing for longer than any edge.
    list.push({ edge: e.edge, dash: `0 ${from.toFixed(1)} ${(to - from).toFixed(1)} 100000` });
    out.set(e.piece, list);
  }
  return out;
}

export function zipSliders(pattern: Zips | null): ZipSlider[] {
  const out: ZipSlider[] = [];
  for (const m of pattern?.closureMarks ?? []) {
    const closure = pattern?.closures?.[m.closure];
    if (m.slider && closure !== undefined) out.push({ piece: m.piece, curve: closure.curve, at: m.atMm, along: m.along });
  }
  return out;
}

/** The step of the zip in the order of sewing: "Monta la cerniera di 22 cm al centro dietro"; of two on one side, "… sul lato sinistro, in alto". */
export function zipStep(closure: (Pick<ClosureView, 'labelCm' | 'place'> & Partial<Pick<ClosureView, 'level'>>) | undefined): string {
  if (closure === undefined || closure.labelCm === 0) return strings.zip.step;
  return `${strings.zip.stepLong.replace('{n}', String(closure.labelCm))}${strings.zip.place[closure.place]}${closure.level ? strings.zip.level[closure.level] : ''}`;
}

/** The step of a zip with its fly: the zip, then what goes on which side. */
export function flyStep(closure: Parameters<typeof zipStep>[0]): string {
  return `${zipStep(closure)}${strings.fly.step}`;
}
