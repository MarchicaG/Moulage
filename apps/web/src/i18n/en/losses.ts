import type { Lost } from '../../generated';
import type { losses as it } from '../it/losses';
import { listOf } from '../list';

const things: Record<keyof Lost, string> = {
  flounce: 'the flounce',
  zip: 'the zip',
  fly: 'the zip with its fly',
  slit: 'the slit',
  pocket: 'the pocket',
  band: 'the waistband',
  facing: 'the facing',
  collar: 'the collar',
  cuff: 'the cuff',
};

const takes = (lost: readonly (keyof Lost)[]) => `takes ${listOf(lost.map((k) => things[k]), 'and')} off the pattern.`;
const undo = '“Undo” puts everything back.';

/** What a tap takes off the pattern, and what is off it already. */
export const losses: typeof it = {
  tap: (lost) => `T${takes(lost).slice(1)}`,
  undo,
  zip: (lost) => `The zip ${takes(lost)} ${undo}`,
  of: (names) => listOf(names, 'or'),
  off: {
    flounce: 'The flounce is not on the pattern now.',
    zip: 'The zip is not on the pattern now.',
    slit: 'The slit is not on the pattern now.',
    pocket: 'The pocket is not on the pattern now.',
    band: 'The waistband is not on the pattern now.',
    facing: 'The facing is not on the pattern now.',
    collar: 'The collar is not on the pattern now.',
    cuff: 'The cuff is not on the pattern now.',
    buttons: 'The buttons are not all on the pattern now.',
  },
};
