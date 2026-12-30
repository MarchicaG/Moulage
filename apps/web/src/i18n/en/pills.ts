import type { pills as it } from '../it/pills';

/** The pills that open the guide, and its frame. */
export const pills: typeof it = {
  guide: {
    pillsLabel: 'How do you want to start?',
    skirt: 'Guide me to a skirt',
    example: 'From an example',
    alone: 'On my own',
    open: 'Guide me',
    close: 'Close the guide',
    trace: 'Trace it for me',
    region: 'Guide',
    step: '{n} of {total}',
    tapMode: 'Tap {mode} at the top.',
    done: 'Done: the PDF is on your computer.',
    replaced: 'You opened another garment: the guide starts again when you like (Guide me, in Examples).',
    doneIn: 'You made your first skirt in {minutes} {unit}.',
    snug: 'The skirt is close-fitting: it stretches by {n}% at its tightest point. That is fine for a close-fitting garment; for more comfort add a dart or some ease.',
  },
};
