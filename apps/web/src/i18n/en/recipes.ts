import type { recipes as it } from '../it/recipes';

/** The guided garments: the sentence of each step, 90 characters at most with its counter ("3 of 11 · "). */
export const recipes: typeof it = {
  skirt: {
    size: 'Choose your size, then tap Lines at the top.',
    waist: 'Tap the waist on the body and choose Trace.',
    hips: 'Tap the hip line and choose Trace.',
    side: 'Choose Left (on a phone, under ⋯), tap the line down the side and choose Trace.',
    front: 'Choose Front (on a phone, under ⋯), then tap the body between waist and hips.',
    back: 'Choose Back (on a phone, under ⋯), then tap the back between waist and hips.',
    hem: 'On the pattern, drag the round arrow under a piece down to lengthen the skirt.',
    centre: 'On Piece 2, the back, tap the edge marked “fold” and choose Seam.',
    zip: 'On the same edge of Piece 2, turn on Zip: the skirt opens there.',
    waistband: 'Tap the waist, the top edge of a piece, and turn on Waistband.',
    print: 'Tap Print, choose A4 or A0 and download the PDF.',
  },
  minutes: (n) => (n === 1 ? 'minute' : 'minutes'),
};
