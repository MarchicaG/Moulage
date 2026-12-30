import type { ClosureChip, PatternView } from '../generated';
import { strings } from '../strings';
import { letterOf, pathData, type PiecePath, type SeamLabel } from './patternLogic';
import { stretchLabel } from './pocketLogic';

/**
 * The fly of the trousers as the UI says and draws it (M8, `docs/plans/M8-patta.md`). Where one is offered, its
 * pieces, the line of its topstitching and why it does not hold come from the core (`ClosureChip.fly`,
 * `PatternView.flies`, `extras`): here are only its words and its paths.
 */

/** What the switch "Coperta dalla patta" shows, and what the row says while it has something to say. */
export interface FlyState {
  curve: number;
  on: boolean;
  /** `null` with the fly off: the sentence is that of the zip. */
  help: string | null;
  tone: 'info' | 'warn';
}

type Flies = Pick<PatternView, 'flies' | 'closures'>;

/** The switch is there only with a zip on the pattern, where the core offers a fly for it. */
export function flyState(chip: ClosureChip, pattern: Flies | null): FlyState | null {
  const { curve, on, fly, problem } = chip;
  if (fly === undefined || !on || problem !== null) return null;
  if (!fly) return { curve, on: false, help: null, tone: 'info' };
  const why = pattern?.flies?.find((f) => pattern.closures?.[f.closure]?.curve === curve)?.problem ?? null;
  // One that does not hold can still be taken away: the zip stays as it is.
  if (why !== null) return { curve, on: true, help: `${strings.fly.problem[why]} ${strings.fly.plain}`, tone: 'warn' };
  return { curve, on: true, help: chip.note === 'moved' ? strings.fly.moved : `${strings.fly.on} ${strings.zip.drag}`, tone: 'info' };
}

/** The line of the topstitching of a fly, in the frame of its piece. */
export interface FlyPath {
  key: number;
  d: string;
}

/** By piece; a fly that does not hold has none. */
export function flyPaths(pattern: Pick<PatternView, 'flies'> | null, geometry: Float32Array): Map<number, FlyPath[]> {
  const out = new Map<number, FlyPath[]>();
  for (const fly of pattern?.flies ?? []) {
    if (fly.problem !== null || fly.stitch.count < 2) continue;
    const list = out.get(fly.piece) ?? [];
    list.push({ key: fly.closure, d: pathData(geometry, fly.stitch.offset, fly.stitch.count) });
    out.set(fly.piece, list);
  }
  return out;
}

/** The letter of the facing on the centre it is sewn to, in the margin: inside is the line of the topstitching. */
export function flyLabels(pattern: Pick<PatternView, 'pieces' | 'flies' | 'closureEdges'> | null, paths: readonly PiecePath[], geometry: Float32Array, scale: number): SeamLabel[] {
  return (pattern?.flies ?? []).flatMap((fly) => {
    const edge = pattern?.closureEdges?.find((e) => e.closure === fly.closure && e.piece === fly.piece && e.openMm !== null);
    if (fly.problem !== null || edge === undefined) return [];
    const label = stretchLabel(pattern, paths, geometry, scale, edge, { key: `fly-${edge.piece}-${edge.edge}`, letter: letterOf(fly.label), outside: true });
    return label === null ? [] : [label];
  });
}
