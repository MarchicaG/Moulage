import type { CurveProblem, CurveView, PieceStatus, PieceView } from '../generated';
import { strings } from '../strings';

/** The name of a piece in the current language: `label` where the core sends one, else the name as it was typed. */
export function shownName(piece: PieceView): string {
  return piece.label ?? piece.name;
}

/**
 * The name to send for a `typed` text. The field shows `shownName`: typing back to what it showed at the `start`
 * gives back the stored name, not its translation.
 */
export function nameToSend(typed: string, start: { name: string; shown: string }): string {
  return typed === start.shown ? start.name : typed;
}

/** "Pezzo N", N counting from 1 in list order: what an empty name is shown as. */
export function defaultPieceName(pieces: readonly PieceView[], id: number): string {
  const index = pieces.findIndex((p) => p.id === id);
  return index < 0 ? strings.pieceDefaultName : `${strings.pieceDefaultName} ${index + 1}`;
}

/** The name shown for a piece: its own in the current language, or "Pezzo N" while empty. */
export function pieceLabel(pieces: readonly PieceView[], id: number): string {
  const piece = pieces.find((p) => p.id === id);
  const name = piece === undefined ? '' : shownName(piece).trim();
  return name === '' ? defaultPieceName(pieces, id) : name;
}

/** What to do about a piece that is not active, in plain words; `''` for an active piece. */
export function statusText(status: PieceStatus, pieces: readonly PieceView[]): string {
  if (status.type === 'twin') return strings.pieceStatus.twin.replace('{other}', pieceLabel(pieces, status.of));
  return strings.pieceStatus[status.type];
}

/** "123 cm²" (whole numbers); `''` while the area is not known. */
export function areaText(areaMm2: number): string {
  if (!Number.isFinite(areaMm2) || areaMm2 <= 0) return '';
  return `${Math.round(areaMm2 / 100)} ${strings.pieceArea}`;
}

/** `#rrggbb` of the `0xRRGGBB` color sent by the core. */
export function cssColor(color: number): string {
  return `#${(color & 0xffffff).toString(16).padStart(6, '0')}`;
}

export interface LineWarning {
  id: number;
  problem: CurveProblem;
  text: string;
}

/** One warning for each curve with a problem; the curve is named by its place in the list ("Linea 2"). */
export function lineWarnings(curves: readonly CurveView[]): LineWarning[] {
  const out: LineWarning[] = [];
  curves.forEach((c, i) => {
    if (c.problem !== null) {
      out.push({ id: c.id, problem: c.problem, text: `${strings.lineProblemTitle} ${i + 1} ${strings.lineProblem[c.problem]}` });
    }
  });
  return out;
}
