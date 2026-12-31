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
  elastic: 'the elastic',
  buttons: 'the buttons',
  open: 'the opening at the centre',
};

const takes = (lost: readonly (keyof Lost)[], words = things) => `takes ${listOf(lost.map((k) => words[k]), 'and')} off the pattern.`;
const undo = '“Undo” puts everything back.';

/** What a tap takes off the pattern, and what is off it already. */
export const losses: typeof it = {
  tap: (lost) => `T${takes(lost).slice(1)}`,
  centre: (lost) => `T${takes(lost, { ...things, buttons: 'the buttons of the other centre' }).slice(1)}`,
  undo,
  without: (lost) => `Turning it off also ${takes(lost)}`,
  zip: (lost) => `The zip ${takes(lost)} ${undo}`,
  noZip: (lost) => `Turning the zip off also ${takes(lost)} ${undo}`,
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
    elastic: 'The elastic is not on the pattern now.',
    buttons: 'The buttons are not all on the pattern now.',
  },
};
