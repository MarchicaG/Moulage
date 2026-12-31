import type { BiasView, PrintMissing } from '../../generated';
import { listOf } from '../list';

/** The seams of a step, each by the letter on its two edges: "A con A e B con B". */
const pairs = (letters: readonly string[]) => listOf(letters.map((l) => `${l} con ${l}`), 'e');
const all = (letters: readonly string[]) => listOf(letters, 'e');

const centre = { back: 'il centro dietro', front: 'il centro davanti' };
const centreFirst = { back: 'Il centro dietro', front: 'Il centro davanti' };
const from = { bottom: 'dal basso', slit: 'dal segno dello spacco' };

/** The stretches of a step that stay open: which seams, when not all of them, and which side. */
const where = ({ letters, side }: Stretch) => `${letters.length === 0 ? '' : `in ${all(letters)} `}${side === null ? '' : side === 'left' ? 'a sinistra ' : 'a destra '}`;

/** The borders finished on the bias, as the cover names them, and how many strips they take. */
const biased = ({ neckline, top, armholes }: BiasView) => ({
  edges: [...(neckline ? ['lo scollo'] : []), ...(top ? ['il bordo in alto'] : []), ...(armholes > 0 ? [armholes === 1 ? 'il giro manica' : 'i giri manica'] : [])],
  strips: Number(neckline) + Number(top) + armholes,
});

/** A stretch that a step does not sew: `letters` is empty when it is on every seam of the step. */
export interface Stretch {
  letters: readonly string[];
  side: 'left' | 'right' | null;
}

export type Centre = 'back' | 'front';

/** Where the sewing of a centre with an opening on top starts: the bottom, or the mark of its slit. */
export type SewFrom = 'bottom' | 'slit';

/** The "ready" line, the fabric, the order of sewing and the marks of the sizes. */
export const ready = {
  ready: 'Pronto per la stampa',
  missing: (what: string) => `Manca: ${what}`,
  /** The reasons of the core said here; the others have the sentences of the print bar and of the table. */
  why: {
    notShown: 'Apri il Cartamodello per sapere se si può stampare.',
    preparing: 'Sto preparando il tavolo…',
    noPieces: 'un pezzo da stampare: creane uno in Pezzi',
  } satisfies Record<Exclude<PrintMissing['why']['type'], 'blocked' | 'warning'> | 'noPieces', string>,
  /** The length comes from the core with its margin (D117): the line only rounds it. */
  fabric: (metres: string, widthCm: string) => `Ti serve ${metres} m di tela alta ${widthCm} cm, compreso un margine per il lavaggio.`,
  tooWide: (p: string, widthCm: string) => `${p} non entra nella tela alta ${widthCm} cm: dividi il pezzo con una linea o fallo più piccolo.`,
  howTo: 'Come si cuce',
  howToTitle: 'Ordine di cucitura',
  /** The steps of the sewing, with the letters of the table; the cover says them one by one. */
  step: {
    dart: (letters: readonly string[]) => `${letters.length === 1 ? 'Chiudi la pince' : 'Chiudi le pince'} ${all(letters)}`,
    seam: (letters: readonly string[]) => `Cuci ${pairs(letters)}`,
    gathered: (letters: readonly string[]) => `Cuci ${pairs(letters)} arricciando`,
    close: (letters: readonly string[]) => `Unisci le due metà: ${pairs(letters)}`,
    /** The waistband, folded in half, on its border. */
    band: (letters: readonly string[]) => `Cuci il cinturino sul bordo: ${pairs(letters)}`,
    facing: (letters: readonly string[]) => `Cuci la paramontura sul bordo e rivoltala dentro: ${pairs(letters)}`,
    /** The shirt collar on its stand, and the cuff (M10). */
    collar: (letters: readonly string[]) => `Prepara il colletto e cucilo sullo scollo: ${pairs(letters)}`,
    cuff: (letters: readonly string[]) => `Prepara il polsino e cucilo sul fondo della manica: ${pairs(letters)}`,
    /** At a waist, in a casing of its own; at the end of a sleeve or of a leg, in the hem. */
    elastic: (letters: readonly string[]) => `Prepara la coulisse e cucila sul bordo: ${pairs(letters)}. Poi infilaci l’elastico`,
    elasticHem: (at: 'sleeve' | 'leg') => `Fai l’orlo in fondo alla ${at === 'sleeve' ? 'manica' : 'gamba'}, con l’elastico dentro`,
    /** As the PDF teaches it: the bags on the pieces, the side seam alone with the mouth left open, the bags closed after. */
    pocket: (letters: readonly string[]) =>
      `Prepara la tasca ${all(letters)}: cuci i sacchi sui due pezzi. Cucendo il fianco salta il tratto tra i due cerchietti doppi, poi chiudi i sacchi`,
    /** The buttoned centre: its facing first, the buttons last of all. */
    lap: (at: Centre) => `Cuci la paramontura ${at === 'back' ? 'dietro' : 'davanti'} sul bordo dell’abbottonatura e rivoltala dentro`,
    /** Under a waistband that does not open there, or before the seam that takes the end of the row (`null`). */
    overlap: (under: Centre | null) =>
      `Sovrapponi i due lati con i bottoni${under === null ? '' : under === 'back' ? ' al centro dietro' : ' al centro davanti'}, centro su centro, sopra il destro di chi indossa il capo, e imbastiscili insieme dentro il margine: ${under === null ? 'la cucitura che segue li prende' : 'il cinturino passa sopra i bottoni e li prende'} come un pezzo solo`,
    buttons: 'Fai le asole sul lato destro e attacca i bottoni sul sinistro',
    /** On a border it is sewn at once; in a seam it is basted to one side, before the seam. */
    flounce: (letters: readonly string[], rings: number, inSeam: boolean) =>
      `Prepara il volant: ${rings > 1 ? `unisci in fila i ${rings} anelli e fai l’orlo` : 'fai l’orlo'}. ${inSeam ? `Imbastiscilo su un lato della cucitura, ${pairs(letters)}: poi la cucitura lo chiude in mezzo` : `Cucilo sul bordo: ${pairs(letters)}`}`,
    /** A centre with no seam, no zip and no buttons. */
    openEdges: (at: Centre) => `Piega dentro i due bordi aperti ${at === 'back' ? 'del centro dietro' : 'del centro davanti'} e cucili, poi cuci dei gancetti per chiuderli`,
    /** The borders finished with a strip that is only a measure on the cover. */
    bias: (on: BiasView) => {
      const { edges, strips } = biased(on);
      return `Rifinisci ${listOf(edges, 'e')} con ${strips === 1 ? 'la striscia' : 'le strisce'} in sbieco`;
    },
    waistStrip: 'Cuci la striscia del cinturino',
    hem: 'Fai l’orlo',
  },
  /**
   * The centre left open to put the garment on (D116, N1 and N4 of the review M5-2): sewn from below up to the mark of
   * the opening (a circle, not a notch), or not sewn at all. The first step with an opening says it; the others only their seam.
   * `cm` is from the top of that seam to the mark.
   */
  opening: {
    /** The only step of the opening, with the mark, and without. */
    marked: (letters: readonly string[], at: Centre, start: SewFrom, cm: string) =>
      `Unisci le due metà: cuci ${pairs(letters)} ${from[start]} fino al segno dell’apertura, a ${cm} cm dalla cima di questa cucitura; più su ${centre[at]} resta aperto per infilare il capo: lì va la cerniera`,
    whole: (letters: readonly string[], at: Centre) => `${centreFirst[at]} (${all(letters)}) non si cuce: resta aperto per infilare il capo, lì va la chiusura`,
    /** Before the first of several steps, with `sew` or `skip` after it; `totalCm` is the whole opening, `null` without a mark. */
    head: (at: Centre, totalCm: string | null) =>
      totalCm === null
        ? `${centreFirst[at]} resta aperto per infilare il capo: lì va la chiusura.`
        : `${centreFirst[at]} resta aperto dal bordo finito in alto del capo fino al segno dell’apertura (${totalCm} cm in tutto), per infilare il capo: lì va la cerniera.`,
    sew: (letters: readonly string[], start: SewFrom, cm: string) => `Unisci le due metà: cuci ${pairs(letters)} ${from[start]} fino al segno dell’apertura, a ${cm} cm dalla cima di questa cucitura, non dall’alto del capo`,
    skip: (letters: readonly string[]) => `Non cucire ${all(letters)}`,
    /** After `sew` and `skip` of the steps that follow. */
    sewPart: '; più su fa parte dell’apertura detta prima',
    skipPart: ': fa parte dell’apertura detta prima',
  },
  /** After a seam with a slit. */
  overSlit: (at: Stretch) => `; ${where(at)}parti dal segno dello spacco: più giù, fino all’orlo, resta aperta`,
  /** After a seam the zip goes in: the PDF never sews that stretch. */
  overZip: (at: Stretch) => `; ${where(at)}lascia aperto il tratto della cerniera`,
  /** What a chip says of its size, to a screen reader. */
  size: {
    seam: (n: number) => `alla ${n} una cucitura non torna`,
    warn: (n: number) => `alla ${n} c’è un avviso sul capo, scritto in Cartamodello`,
    blocked: (n: number) => `alla ${n} il capo non si può stampare`,
    /** A note, the size holds: the zip is longer than its seam there (M8-T13). */
    zip: (n: number) => `alla ${n} la cucitura è più corta della cerniera`,
    wait: (n: number) => `alla ${n} sto controllando`,
  },
  /** The line under the chips when every size says the same. */
  everySize: {
    seam: 'In tutte le taglie una cucitura non torna.',
    warn: 'In tutte le taglie c’è un avviso sul capo, scritto in Cartamodello.',
    blocked: 'In nessuna taglia il capo si può stampare: il motivo è in Cartamodello.',
    zip: 'In tutte le taglie la cucitura è più corta della cerniera.',
  },
  /** The line under the chips: what the first size says, with a capital, and the other sizes. */
  sizesSummary: (first: string, others: readonly number[]) => `${first}${others.length === 0 ? '' : ` (e alla ${others.join(', ')})`}.`,
};
