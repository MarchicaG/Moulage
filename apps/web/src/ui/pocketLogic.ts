import type { ClosureEdgeView, PatternView, PocketChip } from '../generated';
import { strings } from '../strings';
import { letterOf, MIN_TEXT_PX, pointAlong, type PiecePath, type SeamLabel } from './patternLogic';
import type { ZipStretch } from './zipLogic';

/**
 * The pocket in the side seam as the UI says and draws it (M8). Where one can be, on which sides and why not
 * come from the core (`InteractionView.pocket`, `PatternView.pockets`): here are only its words and its paths.
 */

/** What the switch "Tasca" shows; `null` where there is none. */
export interface PocketState {
  curve: number;
  on: boolean;
  disabled: boolean;
  help: string;
  tone: 'info' | 'warn';
}

export function pocketState(chip: PocketChip | null | undefined, pattern: Pick<PatternView, 'pockets'> | null): PocketState | null {
  if (chip == null) return null;
  const { curve, on, problem } = chip;
  // One that is there and does not hold can still be taken away.
  if (problem !== null) return { curve, on, disabled: !on, help: strings.pocket.problem[problem], tone: 'warn' };
  if (!on) return { curve, on, disabled: false, help: `${strings.pocket.offer} ${strings.pocket.inside}`, tone: 'info' };
  const pocket = pattern?.pockets?.find((p) => p.curve === curve);
  const words = [
    pocket === undefined ? '' : strings.pocket.opening.replace('{n}', String(Math.round(pocket.openMm / 10))),
    pocket === undefined ? '' : strings.pocket.sides[pocket.sides],
    strings.pocket.inside,
  ];
  return { curve, on, disabled: false, help: words.filter((w) => w !== '').join(' '), tone: 'info' };
}

/** The stretches of the side seams the bags are sewn to, by piece: a dash along the edge, as for a zip. */
export function pocketStretches(pattern: Pick<PatternView, 'pocketEdges'> | null): Map<number, ZipStretch[]> {
  const out = new Map<number, ZipStretch[]>();
  for (const e of pattern?.pocketEdges ?? []) {
    if (e.openMm === null) continue;
    const [from, to] = e.openMm;
    const list = out.get(e.piece) ?? [];
    list.push({ edge: e.edge, dash: `0 ${from.toFixed(1)} ${(to - from).toFixed(1)} 100000` });
    out.set(e.piece, list);
  }
  return out;
}

/** A letter half way along the stretch `openMm` of an edge, inside the piece or `outside` it, in its margin; `null` where the stretch is too short on screen. */
export function stretchLabel(
  pattern: Pick<PatternView, 'pieces'> | null,
  paths: readonly PiecePath[],
  geometry: Float32Array,
  scale: number,
  e: Pick<ClosureEdgeView, 'piece' | 'edge' | 'openMm'>,
  of: { key: string; letter: string; outside?: boolean },
): SeamLabel | null {
  const span = pattern?.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.span;
  const piece = paths.find((p) => p.id === e.piece);
  if (e.openMm === null || span === undefined || piece === undefined) return null;
  const [from, to] = e.openMm;
  if ((to - from) * scale < 24) return null;
  const { point, inward } = pointAlong(geometry, span.offset, span.count, (from + to) / 2);
  // On the sheets a piece may lie turned a quarter.
  const turn = ([x, y]: readonly [number, number]): [number, number] => (piece.turned === true ? [-y, x] : [x, y]);
  const [x, y] = turn(point);
  const side = of.outside === true ? -1 : 1;
  const [ix, iy] = turn([inward[0] * side, inward[1] * side]);
  const sideways = Math.abs(ix) >= Math.abs(iy);
  const gap = MIN_TEXT_PX * 0.7 + (sideways ? 3 : 5);
  return {
    key: of.key,
    piece: e.piece,
    letter: of.letter,
    text: of.letter,
    off: false,
    gathered: false,
    x: piece.atMm[0] + x,
    y: piece.atMm[1] + y,
    dx: ix * gap,
    dy: iy * gap,
    anchor: sideways ? (ix > 0 ? 'start' : 'end') : 'middle',
    size: 13,
  };
}

/** The letter of each pocket half way along its stretch, inside the piece: the middle of the edge has that of the seam. */
export function pocketLabels(pattern: Pick<PatternView, 'pieces' | 'pockets' | 'pocketEdges'> | null, paths: readonly PiecePath[], geometry: Float32Array, scale: number): SeamLabel[] {
  const out: SeamLabel[] = [];
  for (const e of pattern?.pocketEdges ?? []) {
    const pocket = pattern?.pockets?.[e.closure];
    if (pocket === undefined || pocket.problem !== null || e.openMm === null) continue;
    const [from, to] = e.openMm;
    // Down the side of the trousers the stretch is on two edges: the letter is on the longer.
    const longer = pattern?.pocketEdges?.some((o) => o !== e && o.closure === e.closure && o.piece === e.piece && o.openMm !== null && o.openMm[1] - o.openMm[0] > to - from);
    if (longer === true) continue;
    const label = stretchLabel(pattern, paths, geometry, scale, e, { key: `pocket-${e.piece}-${e.edge}`, letter: letterOf(pocket.label) });
    if (label !== null) out.push(label);
  }
  return out;
}
