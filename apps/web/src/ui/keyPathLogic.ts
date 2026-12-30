import type { LinesView, PatternView, PieceView, RefLineKey } from '../generated';
import { strings } from '../strings';
import { lengthText } from './linesLogic';
import { edgeReadout } from './patternLogic';
import { pieceLabel } from './piecesLogic';

export interface EdgeGroup {
  piece: number;
  name: string;
  edges: { curve: number; text: string }[];
}

/** The edges a tap on the table can select, piece by piece, each with the words of its row; the darts have none. */
export function edgeChoices(pattern: Pick<PatternView, 'pieces' | 'seams' | 'laps'> | null, pieces: readonly PieceView[]): EdgeGroup[] {
  if (pattern === null) return [];
  return pattern.pieces
    .map((p) => ({
      piece: p.id,
      name: pieceLabel(pieces, p.id),
      edges: [...new Set(p.edges.filter((e) => e.kind !== 'dart').map((e) => e.curve))].map((curve) => ({
        curve,
        text: edgeReadout(pattern, [], { type: 'edge', piece: p.id, curve }) ?? '',
      })),
    }))
    .filter((g) => g.edges.length > 0);
}

/** The lines drawn, by number and length. */
export function lineChoices(lines: LinesView | null): { id: number; text: string }[] {
  return (lines?.curves ?? []).map((c, i) => ({ id: c.id, text: `${strings.keys.line(i + 1)} · ${lengthText(c.lengthMm, c.stale)}` }));
}

/** The references that can be traced; with the mirror one of each pair, which gives both. */
export function referenceChoices(symmetry: boolean): RefLineKey[] {
  return (Object.keys(strings.trace) as RefLineKey[]).filter((key) => !symmetry || !key.endsWith('R'));
}
