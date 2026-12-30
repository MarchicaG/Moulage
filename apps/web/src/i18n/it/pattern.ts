import type { PieceCut } from '../../generated';

/** The pattern. */
export const pattern = {
  /** How a piece with the mirror on is cut (`PieceCut`); a piece cut `one` says nothing. */
  cutNote: {
    one: '',
    pair: 'Tagliare 2, uno in specchio',
    fold: 'Tagliare 1 sulla piega',
  } satisfies Record<PieceCut, string>,
};
