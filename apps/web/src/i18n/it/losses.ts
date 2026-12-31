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
  elastic: 'l’elastico',
  buttons: 'i bottoni',
  open: 'l’apertura al centro',
};

const toglie = (lost: readonly (keyof Lost)[], words = things) => `${listOf(lost.map((k) => words[k]), 'e')} dal cartamodello.`;
const undo = '«Annulla» rimette tutto.';

/** What a tap takes off the pattern, said before it is made, and what is off it already. */
export const losses = {
  tap: (lost: readonly (keyof Lost)[]) => `Toglie ${toglie(lost)}`,
  /** Of the chips of a centre: the buttons that go are those down the other. */
  centre: (lost: readonly (keyof Lost)[]) => `Toglie ${toglie(lost, { ...things, buttons: 'i bottoni dell’altro centro' })}`,
  /** After what the taps take away, once. */
  undo,
  /** Under a switch that is on: what goes with it. */
  without: (lost: readonly (keyof Lost)[]) => `Spegnerlo toglie anche ${toglie(lost)}`,
  /** Beside the button that puts the zip the garment needs. */
  zip: (lost: readonly (keyof Lost)[]) => `La cerniera toglie ${toglie(lost)} ${undo}`,
  /** Of the zip that is there: what goes with it when it is taken off. */
  noZip: (lost: readonly (keyof Lost)[]) => `Spegnere la cerniera toglie anche ${toglie(lost)} ${undo}`,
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
    elastic: 'L’elastico ora non è nel cartamodello.',
    buttons: 'I bottoni ora non sono tutti nel cartamodello.',
  },
};
