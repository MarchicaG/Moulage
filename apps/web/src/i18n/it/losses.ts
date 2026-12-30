import { listOf } from '../list';
import type { Lost } from '../../generated';

const things: Record<keyof Lost, string> = {
  flounce: 'il volant',
  zip: 'la cerniera',
  fly: 'la cerniera con la patta',
  slit: 'lo spacco',
  pocket: 'la tasca',
  band: 'il cinturino',
  facing: 'la paramontura',
  collar: 'il colletto',
  cuff: 'il polsino',
};

const toglie = (lost: readonly (keyof Lost)[]) => `${listOf(lost.map((k) => things[k]), 'e')} dal cartamodello.`;
const undo = '«Annulla» rimette tutto.';

/** What a tap takes off the pattern, said before it is made, and what is off it already. */
export const losses = {
  tap: (lost: readonly (keyof Lost)[]) => `Toglie ${toglie(lost)}`,
  /** After what the taps take away, once. */
  undo,
  /** Beside the button that puts the zip the garment needs. */
  zip: (lost: readonly (keyof Lost)[]) => `La cerniera toglie ${toglie(lost)} ${undo}`,
  /** Which of the switches of a row a sentence is about. */
  of: (names: readonly string[]) => listOf(names, 'o'),
  /** Followed by the reason. */
  off: {
    flounce: 'Il volant ora non è nel cartamodello.',
    zip: 'La cerniera ora non è nel cartamodello.',
    slit: 'Lo spacco ora non è nel cartamodello.',
    pocket: 'La tasca ora non è nel cartamodello.',
    band: 'Il cinturino ora non è nel cartamodello.',
    facing: 'La paramontura ora non è nel cartamodello.',
    collar: 'Il colletto ora non è nel cartamodello.',
    cuff: 'Il polsino ora non è nel cartamodello.',
    buttons: 'I bottoni ora non sono tutti nel cartamodello.',
  },
};
