import type { LinesView, Mode, PiecesView, SketchView } from '../generated';
import { strings } from '../strings';

/** The document has neither lines nor pieces: nothing would be lost by opening an example. */
export function documentEmpty(lines: LinesView | null, pieces: PiecesView | null): boolean {
  return (lines?.curves.length ?? 0) === 0 && (pieces?.pieces.length ?? 0) === 0;
}

/** The examples are offered over the body while the document is empty, beside the table not. */
export function showExamplesHint(mode: Mode, lines: LinesView | null, pieces: PiecesView | null): boolean {
  return mode !== 'pattern' && lines !== null && documentEmpty(lines, pieces);
}

/**
 * The notice when an example that is a sketch was refused by the check on this body: the first problem
 * turned into words when there are words for its key, otherwise the plain sentence.
 */
export function exampleRefusedText(sketch: SketchView | null | undefined): string {
  const key = sketch?.state === 'refused' ? sketch.problems[0]?.type : undefined;
  const why = key === undefined ? '' : (strings.exampleRefusedWhy[key] ?? '');
  return strings.exampleRefused.replace('{why}', why);
}
