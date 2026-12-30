import type { tools as it } from '../it/tools';

/** The tools of the edge selected. */
export const tools: typeof it = {
  more: (n) => `More · ${n}`,
  moreLabel: (n) => (n === 1 ? 'More: one other option for this line' : `More: ${n} other options for this line`),
  less: 'Less',
};
