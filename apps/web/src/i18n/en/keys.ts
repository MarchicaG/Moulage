import type { keys as it } from '../it/keys';

/** The lists for who uses the keyboard or a screen reader. */
export const keys: typeof it = {
  edges: 'Edges and seams of the pieces',
  pickEdge: 'Choose an edge or a seam',
  references: 'Body lines to trace',
  pickReference: 'Choose a body line',
  lines: 'Lines you drew',
  pickLine: 'Choose a line you drew',
  line: (n) => `Line ${n}`,
};
