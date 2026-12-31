import type { ClosurePlace, EntryPlace, OpenSide, SpareOpening } from '../../generated';
import { listOf } from '../list';

/** A place of the garment as the start of its measure: "la vita è 70 cm". */
const measured: Record<EntryPlace, string> = {
  neckline: 'lo scollo è',
  top: 'il bordo in alto è',
  bust: 'al seno il capo è',
  waist: 'la vita è',
  hips: 'ai fianchi il capo è',
  hem: 'l’orlo è',
  leg: 'la gamba è',
  sleeve: 'la manica è',
  armhole: 'il giro manica è',
};

const widened: Record<EntryPlace, string> = {
  neckline: 'lo scollo',
  top: 'il bordo in alto',
  bust: 'il capo al seno',
  waist: 'la vita',
  hips: 'il capo ai fianchi',
  hem: 'l’orlo',
  leg: 'la gamba',
  sleeve: 'la manica',
  armhole: 'il giro manica',
};

const theCentre = { back: 'il centro dietro', front: 'il centro davanti' };
const theZip: Record<ClosurePlace, string> = {
  centreFront: 'la cerniera davanti',
  centreBack: 'la cerniera dietro',
  left: 'la cerniera a sinistra',
  right: 'la cerniera a destra',
  line: 'la cerniera',
};

/** What to widen, and by how many whole centimetres. */
export interface Widen {
  at: EntryPlace;
  cm: string;
}

/** An opening to make: how long, whole centimetres, and the letter of its seam. */
export interface ZipToPut {
  cm: string;
  seam: string;
}

/** How the garment is put on, over the table; the numbers are whole centimetres. */
export const entry = {
  feet: 'Si infila dai piedi.',
  head: 'Si infila dalla testa.',
  undone: {
    back: 'Si apre tutto dietro.',
    front: 'Si apre tutto davanti.',
    left: 'Si apre tutto a sinistra.',
    line: 'Si apre tutto lungo una cucitura.',
  } satisfies Record<OpenSide, string>,
  /**
   * It passes, or nearly: a little narrower than what goes through (`effort`), a little wider (`room`), or narrower than
   * the shoulders, where the arms go in one at a time (`arms`). `way` is one of the sentences above, `m` a measure below.
   */
  just: {
    effort: (way: string, m: string) => `${way} È giusto ma si infila, perché il tessuto cede: ${m}.`,
    room: (way: string, m: string) => `${way} Passa con poco spazio: ${m}.`,
    arms: (way: string, m: string) => `${way} Passa un braccio alla volta: ${m}.`,
  },
  /** `opened`: the garment has an opening, and is that wide with it undone. */
  past: (at: EntryPlace, have: string, need: string, opened: boolean) => `${opened ? 'da aperto, ' : ''}${measured[at]} ${have} cm, per i ${need} cm che ci passano`,
  stretch: (m: string) => `Dipende da quanto cede il tessuto: ${m}.`,
  measure: (at: EntryPlace, have: string, need: string) => `${measured[at]} ${have} cm, ne servono ${need}`,
  /** The number is that of the shoulders: they are named. */
  shoulders: (at: EntryPlace, have: string, need: string) => `${measured[at]} ${have} cm, le spalle con le braccia ne misurano ${need}`,
  no: {
    hand: 'Non passa la mano',
    foot: 'Non passa il piede',
    head: 'Non passa la testa',
    shoulders: 'Non passano le spalle',
    bust: 'Non passa dal seno',
    hips: 'Non passa dai fianchi',
    any: 'Non ci si entra',
  },
  /** Over the table in place of "ready", with one of the reasons above after it. */
  notYet: 'Non ci si entra ancora',
  noRemedy: 'Una cerniera non basta: serve più larghezza.',
  two: 'Servono due cerniere.',
  /** Not known, but with the zip of the button beside it is. */
  unsure: 'Potrebbe essere stretto da infilare: con una cerniera ci si entra di sicuro.',
  unsureTwo: 'Potrebbe essere stretto da infilare: con due cerniere ci si entra di sicuro.',
  /** No zip is enough as it is: what to widen, for `zips` more zips (0, 1 or 2) to be. */
  widen(places: readonly Widen[], zips: number): string {
    const w = listOf(places.map((p) => `${widened[p.at]} di ${p.cm} cm`), 'e');
    if (zips === 0) return `Una cerniera non basta: allarga ${w}.`;
    return zips === 1 ? `Una cerniera basta solo se allarghi ${w}.` : `Due cerniere bastano solo se allarghi ${w}.`;
  },
  put: 'Metti la cerniera',
  putTwo: 'Metti le cerniere',
  longer: 'Allunga la cerniera',
  /** For who points at the button: how long and on which seam. */
  putTitle: (zip: ZipToPut) => `${zip.cm} cm, cucitura ${zip.seam}`,
  putTwoTitle: (a: ZipToPut, b: ZipToPut) => `${a.cm} cm, cucitura ${a.seam}, e ${b.cm} cm, cucitura ${b.seam}`,
  /** What the last buttons did: the other centre, now sewn, and the zip taken away; one of the two at least. */
  buttonsDone(sewn: 'back' | 'front' | null, zip: ClosurePlace | null): string {
    const did: string[] = [];
    if (sewn !== null) did.push(`${theCentre[sewn]} ora è cucito`);
    if (zip !== null) did.push(`${theZip[zip]}, chiusa sotto il cinturino, è tolta e lì si cuce`);
    return `I bottoni bastano per infilarlo: ${did.join('; ')}. Annulla rimette tutto.`;
  },
  /** An opening too many beside the buttons: a centre left open or a zip. */
  spare: {
    open: ({ centre }) => `I bottoni bastano per infilarlo: ${theCentre[centre]} è ancora aperto, senza chiusura: puoi cucirlo.`,
    openNeeded: ({ centre }) => `I bottoni non bastano per infilarlo, e ${theCentre[centre]} resta aperto senza chiusura: lì serve una cerniera.`,
    zip: ({ zip }) => `I bottoni bastano per infilarlo: ${theZip[zip]} non serve più: puoi toglierla.`,
    zipShut: ({ zip }) => `I bottoni bastano per infilarlo: ${theZip[zip]} resta chiusa sotto il cinturino e non si apre: puoi toglierla.`,
  } satisfies Record<SpareOpening['kind'], (at: { centre: 'back' | 'front'; zip: ClosurePlace }) => string>,
};
