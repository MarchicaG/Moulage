import type { BiasView } from '../../generated';
import type { ready as it, Stretch } from '../it/ready';
import { listOf } from '../list';

/** The seams of a step, each by the letter on its two edges: "A to A and B to B". */
const pairs = (letters: readonly string[]) => listOf(letters.map((l) => `${l} to ${l}`), 'and');
const all = (letters: readonly string[]) => listOf(letters, 'and');

const centre = { back: 'the centre back', front: 'the centre front' };
const centreFirst = { back: 'The centre back', front: 'The centre front' };
const from = { bottom: 'from the bottom', slit: 'from the circle of the slit' };

/** The stretches of a step that stay open: "on C, on the left, ". */
const where = ({ letters, side }: Stretch) => `${letters.length === 0 ? '' : `on ${all(letters)}, `}${side === null ? '' : `on the ${side}, `}`;

/** The borders finished on the bias, as the cover names them, and how many strips they take. */
const biased = ({ neckline, top, armholes }: BiasView) => ({
  edges: [...(neckline ? ['the neckline'] : []), ...(top ? ['the top edge'] : []), ...(armholes > 0 ? [armholes === 1 ? 'the armhole' : 'the armholes'] : [])],
  strips: Number(neckline) + Number(top) + armholes,
});

/** The "ready" line, the fabric, the order of sewing and the marks of the sizes. */
export const ready: typeof it = {
  ready: 'Ready to print',
  missing: (what) => `Not ready: ${what}`,
  why: {
    notShown: 'Open Pattern to see whether it can be printed.',
    preparing: 'Preparing the table…',
    noPieces: 'there is no piece yet, make one in Pieces',
  },
  fabric: (metres, widthCm) => `You need ${metres} m of fabric ${widthCm} cm wide, including an allowance for shrinkage.`,
  tooWide: (p, widthCm) => `${p} does not fit on fabric ${widthCm} cm wide: divide it with a line or make it smaller.`,
  howTo: 'How to sew it',
  howToTitle: 'Order of sewing',
  step: {
    dart: (letters) => `Sew ${letters.length === 1 ? 'dart' : 'darts'} ${all(letters)}`,
    seam: (letters) => `Sew ${pairs(letters)}`,
    gathered: (letters) => `Sew ${pairs(letters)}, gathering the longer side`,
    close: (letters) => `Join the two halves: sew ${pairs(letters)}`,
    band: (letters) => `Sew the waistband to the edge: ${pairs(letters)}`,
    facing: (letters) => `Sew the facing to the edge and turn it to the inside: ${pairs(letters)}`,
    collar: (letters) => `Make the collar and sew it to the neckline: ${pairs(letters)}`,
    cuff: (letters) => `Make the cuff and sew it to the end of the sleeve: ${pairs(letters)}`,
    elastic: (letters) => `Make the casing and sew it to the edge: ${pairs(letters)}. Then pass the elastic through it`,
    elasticHem: (at) => `Sew the hem at the end of the ${at}, with the elastic inside it`,
    pocket: (letters) =>
      `Prepare pocket ${all(letters)}: sew the pocket bags to the two pieces. When you sew the side seam, skip the part between the two double circles, then close the bags`,
    lap: (at) => `Sew the button facing to the ${at} edge and turn it to the inside`,
    overlap: (under) =>
      `Lay the two sides with the buttons one over the other${under === null ? '' : ` at ${centre[under]}`}, centre on centre, the wearer’s right on top, and tack them together inside the seam allowance: ${under === null ? 'the next seam takes' : 'the waistband goes over the buttons and takes'} them as one piece`,
    // Not "on the right side": that is also a side of the fabric.
    buttons: 'Make the buttonholes on the wearer’s right and sew the buttons on the wearer’s left',
    flounce: (letters, rings, inSeam) =>
      `Prepare the flounce: ${rings > 1 ? `join its ${rings} rings end to end and hem it` : 'hem it'}. ${inSeam ? `Tack it to one side of the seam, ${pairs(letters)}: the seam then closes over it` : `Sew it to the edge: ${pairs(letters)}`}`,
    openEdges: (at) => `Turn in the two open edges of ${centre[at]} and sew them down, then sew on hooks and eyes to close them`,
    bias: (on) => {
      const { edges, strips } = biased(on);
      return `Finish ${listOf(edges, 'and')} with the bias ${strips === 1 ? 'strip' : 'strips'}`;
    },
    waistStrip: 'Sew on the strip of the waistband',
    hem: 'Sew the hem',
  },
  opening: {
    marked: (letters, at, start, cm) =>
      `Join the two halves: sew ${pairs(letters)} ${from[start]} up to the circle, ${cm} cm from the top of this seam; above it ${centre[at]} stays open so that you can put the garment on: the zip goes there`,
    whole: (letters, at) => `Do not sew ${centre[at]} (${all(letters)}): it stays open so that you can put the garment on, and the fastening goes there`,
    head: (at, totalCm) =>
      totalCm === null
        ? `${centreFirst[at]} stays open so that you can put the garment on: the fastening goes there.`
        : `${centreFirst[at]} stays open from the finished top edge of the garment down to the circle (${totalCm} cm in all), so that you can put the garment on: the zip goes there.`,
    sew: (letters, start, cm) => `Join the two halves: sew ${pairs(letters)} ${from[start]} up to the circle, ${cm} cm from the top of this seam, not from the top of the garment`,
    skip: (letters) => `Do not sew ${all(letters)}`,
    sewPart: '; above that, the seam is part of the opening already described',
    skipPart: ': it is part of the opening already described',
  },
  overSlit: (at) => `; ${where(at)}start from the circle of the slit: below it, down to the hem, the seam stays open`,
  overZip: (at) => `; ${where(at)}leave the part for the zip open`,
  size: {
    seam: (n) => `at size IT ${n} a seam does not match`,
    warn: (n) => `at size IT ${n} there is a warning about the garment, written in Pattern`,
    blocked: (n) => `at size IT ${n} the garment cannot be printed`,
    zip: (n) => `at size IT ${n} the seam is shorter than the zip`,
    wait: (n) => `at size IT ${n} the check is still running`,
  },
  everySize: {
    seam: 'At every size a seam does not match.',
    warn: 'At every size there is a warning about the garment, written in Pattern.',
    blocked: 'The garment cannot be printed at any size: the reason is in Pattern.',
    zip: 'At every size the seam is shorter than the zip.',
  },
  sizesSummary: (first, others) => `${first}${others.length === 0 ? '' : ` (and at ${others.map((n) => `IT ${n}`).join(', ')})`}.`,
};
