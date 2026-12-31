import type { ClosurePlace, EntryPlace } from '../../generated';
import type { entry as it } from '../it/entry';
import { listOf } from '../list';

/** A place of the garment as the start of its measure: "the waist is 70 cm". */
const measured: Record<EntryPlace, string> = {
  neckline: 'the neckline is',
  top: 'the top edge is',
  bust: 'at the bust the garment is',
  waist: 'the waist is',
  hips: 'at the hips the garment is',
  hem: 'the hem is',
  leg: 'the leg is',
  sleeve: 'the sleeve is',
  armhole: 'the armhole is',
};

const widened: Record<EntryPlace, string> = {
  neckline: 'the neckline',
  top: 'the top edge',
  bust: 'the garment at the bust',
  waist: 'the waist',
  hips: 'the garment at the hips',
  hem: 'the hem',
  leg: 'the leg',
  sleeve: 'the sleeve',
  armhole: 'the armhole',
};

const theCentre = { back: 'the centre back', front: 'the centre front' };
const theZip: Record<ClosurePlace, string> = {
  centreFront: 'the front zip',
  centreBack: 'the back zip',
  left: 'the zip on the left',
  right: 'the zip on the right',
  line: 'the zip',
};

/** How the garment is put on, over the table; the numbers are whole centimetres. */
export const entry: typeof it = {
  feet: 'You step into it, feet first.',
  head: 'You put it on over your head.',
  undone: {
    back: 'It opens completely at the back.',
    front: 'It opens completely at the front.',
    left: 'It opens completely on the left.',
    line: 'It opens completely along a seam.',
  },
  just: {
    effort: (way, m) => `${way} It is snug but it goes on, because the fabric gives: ${m}.`,
    room: (way, m) => `${way} It goes on with little room to spare: ${m}.`,
    arms: (way, m) => `${way} It goes on one arm at a time: ${m}.`,
  },
  past: (at, have, need, opened) => `${opened ? 'with the opening undone, ' : ''}${measured[at]} ${have} cm, for the ${need} cm that go through it`,
  stretch: (m) => `It depends on how much the fabric stretches: ${m}.`,
  measure: (at, have, need) => `${measured[at]} ${have} cm, and ${need} cm are needed`,
  shoulders: (at, have, need) => `${measured[at]} ${have} cm, and the shoulders with the arms measure ${need} cm`,
  no: {
    hand: 'The hand does not go through',
    foot: 'The foot does not go through',
    head: 'The head does not go through',
    shoulders: 'The shoulders do not go through',
    bust: 'It does not go past the bust',
    hips: 'It does not go past the hips',
    any: 'You cannot get into it',
  },
  notYet: 'You cannot get into it yet',
  noRemedy: 'A zip is not enough: it needs more width.',
  two: 'It needs two zips.',
  unsure: 'It may be tight to get into: with a zip you surely can.',
  unsureTwo: 'It may be tight to get into: with two zips you surely can.',
  widen(places, zips) {
    const w = listOf(places.map((p) => `${widened[p.at]} by ${p.cm} cm`), 'and');
    if (zips === 0) return `A zip is not enough: widen ${w}.`;
    return zips === 1 ? `One zip is enough only if you widen ${w}.` : `Two zips are enough only if you widen ${w}.`;
  },
  put: 'Add the zip',
  putTwo: 'Add the zips',
  longer: 'Make the zip longer',
  putTitle: (zip) => `${zip.cm} cm, seam ${zip.seam}`,
  putTwoTitle: (a, b) => `${a.cm} cm, seam ${a.seam}, and ${b.cm} cm, seam ${b.seam}`,
  buttonsDone(sewn, zip) {
    const did: string[] = [];
    if (sewn !== null) did.push(`${theCentre[sewn]} is now sewn`);
    if (zip !== null) did.push(`${theZip[zip]}, shut under the waistband, is gone and you sew the seam there`);
    return `The buttons are enough to put it on: ${did.join('; ')}. “Undo” puts everything back.`;
  },
  spare: {
    open: ({ centre }) => `The buttons are enough to put it on: ${theCentre[centre]} is still open, with no fastening: you can sew it.`,
    openNeeded: ({ centre }) => `The buttons are not enough to put it on, and ${theCentre[centre]} stays open with no fastening: it needs a zip.`,
    zip: ({ zip }) => `The buttons are enough to put it on: ${theZip[zip]} is no longer needed: you can remove it.`,
    zipShut: ({ zip }) => `The buttons are enough to put it on: ${theZip[zip]} is shut under the waistband and does not open: you can remove it.`,
  },
};
