import type { ElasticAt } from '../../generated';
import type { elastic as it } from '../it/elastic';

const opens = (at: ElasticAt, pair: boolean): string => (at === 'waist' ? 'The waist' : `${pair ? 'Each' : 'The'} ${at}`);
const passes: Record<ElasticAt, string> = { waist: 'the hips', sleeve: 'the hand', leg: 'the foot' };

/** The elastic of a waist, of a sleeve or of a leg. */
export const elastic: typeof it = {
  name: 'Elastic',
  width: (mm) => `${mm} mm`,
  slider: 'Width of the elastic',
  offer: {
    waist: 'Elastic waist: you step into it, with no zip.',
    sleeve: 'Elastic hem: it opens for the hand, then draws the sleeve in.',
    leg: 'Elastic hem: it opens for the foot, then draws the leg in.',
  },
  on: (at, ring, worn, pair) => `${opens(at, pair)} opens to ${ring} cm to let ${passes[at]} through; the elastic brings it back to ${worn}.`,
  wide: (at, ring, pair) => `${opens(at, pair)} is already ${ring} cm around and lets ${passes[at]} through: it opens no further, and the elastic gathers nothing.`,
  darts: 'You can delete the darts.',
  instead: 'It takes the place of the elastic.',
  here: 'There is elastic in this edge: remove it first.',
  remedyOr: 'Or put elastic here',
  remedy: 'Put elastic here',
  half: 'This is half a garment: a waistband or elastic needs the whole waist.',
  mirror: 'Turn on Mirror',
  across: 'This is half a garment: a waistband or elastic needs the whole waist. Draw the other half too; or delete the lines that cross the centre and turn on Mirror.',
  problem: {
    notHere: 'Elastic goes on a waist you step into, or on the end of a sleeve or a leg.',
    taken: 'This edge already has a waistband, a facing, a cuff or a flounce: keep only one.',
    opening: 'A zip, a slit or buttons reach this edge: with elastic you get in without them.',
    noRoom: 'This piece cannot open enough here. Make it longer, or remove the darts.',
    length: 'This edge is too short or too long for elastic.',
  },
};
